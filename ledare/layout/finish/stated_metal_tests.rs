// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The stated metal's answers on gf180mcuD's and sky130A's rules, each the
//! old techniques.py's on the same shapes before its port (scratch's
//! generator ran it on these seeded cases), and the corners that none
//! reaches: each statement's words asked only where a problem names it, a
//! layer that isn't a metal, an edge past 64 bits, the kinds of the rows'
//! declarations, and the grid's reads, counted, of many shapes.
//! draw_stated_techniques_test tests them through `finish`.

use std::cell::Cell as Counted;
use std::convert::Infallible;

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use super::*;

use crate::index::READ;

fn tech(name: &str) -> Tech {
    let variable = match name {
        "gf180mcuD" => "GF180MCUD",
        "sky130A" => "SKY130A",
        _ => panic!("no PDK {name}"),
    };
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let pdk = Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes");
    Tech::new(pdk).expect("it has layout rules")
}

type Edges = (i64, i64, i64, i64);
type Given = (&'static str, Edges, &'static str, bool);
type Answer = Result<&'static [&'static str], (&'static str, &'static str)>;

pub(super) struct SpacedCase {
    pdk: &'static str,
    shapes: &'static [Given],
    statements: &'static [(
        &'static [&'static str],
        &'static [&'static str],
        i64,
        &'static str,
    )],
    answer: Answer,
}

pub(super) struct WidenedCase {
    pdk: &'static str,
    shapes: &'static [Given],
    statements: &'static [(
        &'static [&'static str],
        i64,
        &'static [&'static str],
        &'static str,
    )],
    answer: Answer,
}

pub(super) struct ClearedCase {
    shapes: &'static [(&'static str, Edges, &'static str)],
    rows: Edges,
    /// Each row's name, and its devices, or its taps' net.
    cells: &'static [(&'static str, Result<&'static [&'static str], &'static str>)],
    statements: &'static [(&'static [&'static str], &'static str)],
    devices: &'static [(&'static str, [&'static str; 4])],
    layers: &'static [&'static str],
    metal: Option<&'static [Given]>,
    answer: Answer,
}

/// The cut between m1 and m2 of `tech`'s rules.
fn m1_to_m2(tech: &Tech) -> pdk_rust_proto::ledare::Cut {
    let index = tech.cut_between("m1", "m2").expect("a cut from m1 to m2");
    tech.pdk().layout.cuts[index].clone()
}

fn r((x0, y0, x1, y1): Edges) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

fn metal(given: &[Given]) -> Vec<Metal<'static>> {
    (given.iter())
        .map(|&(layer, edges, net, relaxed_strip)| Metal {
            layer,
            rect: r(edges),
            net,
            relaxed_strip,
            layer_read: true,
            net_read: true,
        })
        .collect()
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// Python's words of a coordinate past 64 bits (`_core`'s `past_64_bits`).
const PAST_64_BITS: &str = "a coordinate past the 64 bits that a Rect or a Transform holds";

/// A refusal as Python raised it: its type's name and its words.
fn raised(refusal: Refusal<Infallible>) -> (String, String) {
    let (kind, words) = match refusal {
        Refusal::Index(words) => ("IndexError", words.to_owned()),
        Refusal::Empty(empty) => ("ValueError", empty.to_string()),
        Refusal::Value(words) => ("ValueError", words),
        Refusal::Overflow => ("OverflowError", PAST_64_BITS.to_owned()),
        Refusal::Drawn(devices::Error::Tech(tech::Error::Rules(words))) => ("TechError", words),
        Refusal::Drawn(other) => ("Drawn", format!("{other:?}")),
        Refusal::UnreadableLayer(i) => ("UnicodeEncodeError", format!("layer of shape {i}")),
        Refusal::UnreadableNet(i) => ("UnicodeEncodeError", format!("net of shape {i}")),
        Refusal::Key(key) => ("KeyError", key),
        Refusal::Arithmetic(failure) => (failure.class(), failure.to_string()),
        Refusal::Raised(never) => match never {},
    };
    (kind.to_owned(), words)
}

fn compared(found: Result<Vec<String>, Refusal<Infallible>>, answer: &Answer, case: usize) {
    match (found, answer) {
        (Ok(found), Ok(expected)) => assert_eq!(found, *expected, "case {case}"),
        (Err(refusal), Err((kind, words))) => {
            assert_eq!(
                raised(refusal),
                (kind.to_string(), words.to_string()),
                "case {case}"
            )
        }
        (found, answer) => panic!(
            "case {case}: {:?} against {answer:?}",
            found.map_err(raised)
        ),
    }
}

/// A problem of `uncleared_rows`' parts as its words: a statement's its
/// given words, a net its shape's.
fn written(problems: &[Vec<Part>], words: &[&str], metal: &[Metal<'_>]) -> Vec<String> {
    (problems.iter())
        .map(|parts| {
            (parts.iter())
                .map(|part| match part {
                    Part::Text(text) => text.clone(),
                    Part::Statement(k) => words[*k].to_owned(),
                    Part::Net(i) => metal[*i].net.to_owned(),
                })
                .collect()
        })
        .collect()
}

/// `words` of the statements' given words, counting the asks.
fn said<'w>(
    words: &'w [&'static str],
    asked: &'w Counted<usize>,
) -> impl FnMut(usize) -> Result<String, Infallible> + 'w {
    move |k| {
        asked.set(asked.get() + 1);
        Ok(words[k].to_owned())
    }
}

/// How many of `found`'s problems name a statement, which its words open.
fn named(found: &[String], words: &[&str]) -> usize {
    (found.iter())
        .filter(|p| words.iter().any(|w| p.starts_with(&format!("{w}: "))))
        .count()
}

#[test]
fn the_spacings_answer_as_the_python_did() {
    let techs = [tech("gf180mcuD"), tech("sky130A")];
    for (k, case) in spaced_cases().iter().enumerate() {
        let tech = &techs[usize::from(case.pdk == "sky130A")];
        let statements: Vec<Spaced> = (case.statements.iter())
            .map(|(a, b, times, _)| Spaced {
                a: owned(a),
                b: owned(b),
                times: *times,
            })
            .collect();
        let words: Vec<&str> = case.statements.iter().map(|s| s.3).collect();
        let asked = Counted::new(0);
        let found = unspaced_nets(
            tech,
            &metal(case.shapes),
            &statements,
            &mut said(&words, &asked),
        );
        if let Ok(found) = &found {
            assert_eq!(
                asked.get(),
                named(found, &words),
                "case {k}: words asked once a problem"
            );
        }
        compared(found, &case.answer, k);
    }
}

#[test]
fn the_widths_answer_as_the_python_did() {
    let techs = [tech("gf180mcuD"), tech("sky130A")];
    for (k, case) in widened_cases().iter().enumerate() {
        let tech = &techs[usize::from(case.pdk == "sky130A")];
        let statements: Vec<Widened> = (case.statements.iter())
            .map(|(nets, nm, layers, _)| Widened {
                nets: owned(nets),
                nm: *nm,
                layers: owned(layers),
            })
            .collect();
        let words: Vec<&str> = case.statements.iter().map(|s| s.3).collect();
        let asked = Counted::new(0);
        let found = narrow_wires(
            tech,
            &metal(case.shapes),
            &statements,
            &mut |_| Ok(()),
            &mut said(&words, &asked),
        );
        if let Ok(found) = &found {
            assert_eq!(
                asked.get(),
                named(found, &words),
                "case {k}: words asked once a problem"
            );
        }
        compared(found, &case.answer, k);
    }
}

#[test]
fn the_rows_kept_clear_answer_as_the_python_did() {
    for (k, case) in cleared_cases().iter().enumerate() {
        let shapes: Vec<Shape<'_>> = (case.shapes.iter().enumerate())
            .map(|(i, &(layer, edges, net))| Shape {
                layer,
                rect: r(edges),
                net,
                id: i,
                rect_id: i,
            })
            .collect();
        let cells: Vec<Cell<'_>> = (case.cells.iter())
            .map(|&(name, own)| Cell {
                name,
                own: match own {
                    Ok(devices) => Own::Transistors(devices.to_vec()),
                    Err(net) => Own::Taps(net),
                },
            })
            .collect();
        let statements: Vec<Cleared> = (case.statements.iter())
            .map(|(rows, _)| Cleared { rows: owned(rows) })
            .collect();
        let words: Vec<&str> = case.statements.iter().map(|s| s.1).collect();
        let devices: Vec<(String, Mosfet)> = (case.devices.iter())
            .map(|(name, [d, g, s, b])| {
                let mosfet = Mosfet {
                    d: d.to_string(),
                    g: g.to_string(),
                    s: s.to_string(),
                    b: b.to_string(),
                    ..Default::default()
                };
                (name.to_string(), mosfet)
            })
            .collect();
        // The metal given, or the cell's own shapes, as the Python read
        // `shapes` where it was given none.
        let over = match case.metal {
            Some(given) => metal(given),
            None => (case.shapes.iter())
                .map(|&(layer, edges, net)| Metal {
                    layer,
                    rect: r(edges),
                    net,
                    relaxed_strip: false,
                    layer_read: true,
                    net_read: true,
                })
                .collect(),
        };
        let asked = Counted::new(0);
        let found = uncleared_rows(
            &shapes,
            &r(case.rows),
            &cells,
            &statements,
            &devices,
            case.layers,
            &over,
            &|_| Ok::<_, Infallible>(Vec::new()),
            &mut |_, _| {
                asked.set(asked.get() + 1);
                Ok(())
            },
        );
        // Each statement's words asked once, where the Python read them:
        // where its rows can't be named, or before its span is read.
        if let Ok(found) = &found {
            let miscounted = found.len() == 1
                && !found[0]
                    .iter()
                    .any(|part| matches!(part, Part::Statement(_)));
            let expected = if miscounted { 0 } else { statements.len() };
            assert_eq!(
                asked.get(),
                expected,
                "case {k}: words asked once a statement"
            );
        }
        compared(
            found.map(|found| written(&found, &words, &over)),
            &case.answer,
            k,
        );
    }
}

#[test]
fn a_widths_own_check_is_asked_in_its_turn() {
    // The second width fails its own check: the first's problems are found
    // first, and the second's refusal ends the check, as the Python's
    // `sized_layers` raised it there; the third is never read.
    let tech = tech("sky130A");
    let narrow = Metal {
        layer: "m2",
        rect: Rect::new(0, 0, 5000, 100),
        net: "a",
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    };
    let width = |nm: i64| Widened {
        nets: vec!["a".to_owned()],
        nm,
        layers: Vec::new(),
    };
    let asked = Counted::new(0);
    let found = narrow_wires(
        &tech,
        &[narrow],
        &[width(400), width(0), width(400)],
        &mut |k| {
            asked.set(asked.get() + 1);
            if k == 1 { Err("refused") } else { Ok(()) }
        },
        &mut |_| Ok("width".to_owned()),
    );
    assert_eq!(found, Err(Refusal::Raised("refused")));
    assert_eq!(asked.get(), 2);
}

#[test]
fn a_rows_declaration_is_of_the_kind_that_the_statements_read() {
    for (declared, kind) in [
        (Declared::Transistors, "transistors"),
        (Declared::Taps, "taps"),
        (Declared::Resistors, "resistors"),
        (Declared::Capacitors, "capacitors"),
        (Declared::CapacitorUnits, "capacitors"),
        (Declared::Diodes, "diodes"),
        (Declared::Instances, "taps"),
    ] {
        assert_eq!(row_kind(declared), kind);
        assert!(
            RowKind::named(kind).is_some(),
            "{kind} is a kind that the statements read"
        );
    }
}

#[test]
fn a_width_on_a_layer_that_isnt_a_metal_is_pythons_value_error() {
    // "poly" has a least width, so that its pads' length reads the metals'
    // index, which holds no "poly": Python's `tuple.index` ValueError.
    let tech = tech("sky130A");
    let wire = Metal {
        layer: "poly",
        rect: Rect::new(0, 0, 5000, 100),
        net: "a",
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    };
    let statement = Widened {
        nets: vec!["a".to_owned()],
        nm: 400,
        layers: vec!["poly".to_owned()],
    };
    let found = narrow_wires(&tech, &[wire], &[statement], &mut |_| Ok(()), &mut |_| {
        Ok::<_, Infallible>("width(\"a\", 400, layers=\"poly\")".to_owned())
    });
    assert_eq!(
        found.map_err(raised),
        Err((
            "ValueError".to_owned(),
            "tuple.index(x): x not in tuple".to_owned()
        ))
    );
}

#[test]
fn a_width_on_a_layer_that_the_pdk_lacks_is_its_rules_error() {
    // A wire on "m9", which sky130A lacks: its pads' length reads the
    // layer's least width, which the rules refuse, as Python's `Tech`
    // raised its TechError.
    let tech = tech("sky130A");
    let wire = Metal {
        layer: "m9",
        rect: Rect::new(0, 0, 5000, 100),
        net: "a",
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    };
    let statement = Widened {
        nets: vec!["a".to_owned()],
        nm: 400,
        layers: vec!["m9".to_owned()],
    };
    let found = narrow_wires(&tech, &[wire], &[statement], &mut |_| Ok(()), &mut |_| {
        Ok::<_, Infallible>("width(\"a\", 400, layers=\"m9\")".to_owned())
    });
    assert_eq!(
        found.map_err(raised),
        Err((
            "TechError".to_owned(),
            "sky130A has no layer 'm9'".to_owned()
        ))
    );
}

#[test]
fn a_pad_grown_past_64_bits_is_pythons_overflow() {
    // A pad's cut at the edge of 64 bits, whose group's bound, grown by its
    // enclosure, passes them: the OverflowError of Python's `Rect`.
    let tech = tech("sky130A");
    let via = m1_to_m2(&tech);
    let top = i64::MAX - 10;
    let cut = Metal {
        layer: &via.name,
        rect: Rect::new(top - 150, 0, top, 150),
        net: "a",
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    };
    let pad = Metal {
        layer: "m2",
        rect: Rect::new(top - 5000, 0, top, 150),
        net: "a",
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    };
    let statement = Widened {
        nets: vec!["a".to_owned()],
        nm: 400,
        layers: Vec::new(),
    };
    let found = narrow_wires(
        &tech,
        &[cut, pad],
        &[statement],
        &mut |_| Ok(()),
        &mut |_| Ok::<_, Infallible>(String::new()),
    );
    assert_eq!(
        found.map_err(raised),
        Err(("OverflowError".to_owned(), PAST_64_BITS.to_owned()))
    );
}

/// A shape of `net` on `layer`, each read or not as given.
fn shape_of(
    layer: &'static str,
    net: &'static str,
    rect: Rect,
    layer_read: bool,
    net_read: bool,
) -> Metal<'static> {
    Metal {
        layer,
        rect,
        net,
        relaxed_strip: false,
        layer_read,
        net_read,
    }
}

#[test]
fn a_name_that_isnt_unicode_is_refused_only_where_the_python_read_it() {
    // Commit a4469038c: the Python compared a shape's layer and net with the
    // names that it read, which a name that isn't valid Unicode equals
    // none of, and refused one only where it read it as text: a stated
    // net's shape's layer, which `Tech.is_cut` read, and a crossing net,
    // which the words of a clearance hold.
    let tech = tech("gf180mcuD");
    let wire = shape_of("m2", "a", Rect::new(0, 0, 5000, 400), true, true);
    let width = Widened {
        nets: vec!["a".to_owned()],
        nm: 400,
        layers: Vec::new(),
    };
    let check = |shapes: &[Metal<'_>]| {
        narrow_wires(
            &tech,
            shapes,
            std::slice::from_ref(&width),
            &mut |_| Ok(()),
            &mut |_| Ok::<_, Infallible>("width".to_owned()),
        )
    };
    // A's shape on an unreadable layer: its `is_cut` refused it.
    let unreadable = shape_of("", "a", Rect::new(0, 0, 10, 10), false, true);
    assert_eq!(check(&[wire, unreadable]), Err(Refusal::UnreadableLayer(1)));
    // Another net's, or an unreadable net's, the Python never asked of.
    let other = shape_of("", "b", Rect::new(0, 0, 10, 10), false, true);
    let neither = shape_of("", "", Rect::new(0, 0, 10, 10), false, false);
    let net_unread = shape_of("m2", "", Rect::new(0, 0, 100, 5000), true, false);
    assert_eq!(check(&[wire, other, neither, net_unread]), Ok(Vec::new()));
    // A spacing compares names alone: an unreadable one is of no set.
    let spacing = Spaced {
        a: vec!["a".to_owned()],
        b: vec!["b".to_owned()],
        times: 1,
    };
    let b = shape_of("m2", "b", Rect::new(0, 10_000, 5000, 10_400), true, true);
    let near = shape_of("m2", "", Rect::new(0, 500, 5000, 900), true, false);
    let found = unspaced_nets(&tech, &[wire, b, near, other], &[spacing], &mut |_| {
        Ok::<_, Infallible>("spacing".to_owned())
    });
    assert_eq!(found, Ok(Vec::new()));
    // A clearance's crossing net, which its words would hold, is refused;
    // one that doesn't cross, or of a layer that it doesn't keep, isn't.
    let shapes = [Shape {
        layer: "diff",
        rect: Rect::new(0, 0, 1000, 1000),
        net: "",
        id: 0,
        rect_id: 0,
    }];
    let cells = [Cell {
        name: "r0",
        own: Own::Transistors(vec!["M1"]),
    }];
    // "x\ud800" by its code points, after "b".
    let cleared =
        |metal: &[Metal<'_>], words: &mut dyn FnMut(usize, Asked) -> Result<(), &'static str>| {
            uncleared_rows(
                &shapes,
                &Rect::new(-100, -100, 2000, 1100),
                &cells,
                &[Cleared {
                    rows: vec!["r0".to_owned()],
                }],
                &[],
                &["m1"],
                metal,
                &|_| Ok(vec![0x78, 0xd800]),
                words,
            )
        };
    let crossing = shape_of("m1", "", Rect::new(100, 100, 200, 900), true, false);
    let b = shape_of("m1", "b", Rect::new(300, 100, 400, 900), true, true);
    let away = shape_of("m1", "", Rect::new(5000, 100, 5100, 900), true, false);
    let other_layer = shape_of("", "", Rect::new(100, 100, 200, 900), false, false);
    let found = cleared(&[away, other_layer, crossing, b], &mut |_, how| {
        assert_eq!(
            how,
            Asked::Str,
            "a clearance's words by `str` before `_crossed`"
        );
        Ok(())
    });
    assert_eq!(
        found,
        Ok(vec![vec![
            Part::Statement(0),
            Part::Text(": ".to_owned()),
            Part::Text("m1 of ".to_owned()),
            Part::Text("b".to_owned()),
            Part::Text(" and ".to_owned()),
            Part::Net(2),
            Part::Text(
                " crosses its span, its rows' diffusion from x = 0 to 1 um and its rows from y = \
                 0 to 1 um, where only its own nets' metal may"
                    .to_owned()
            ),
        ]])
    );
    assert_eq!(
        cleared(&[away, other_layer], &mut |_, _| Ok(())),
        Ok(Vec::new())
    );
    // The statement's words asked before its span is read, as the Python's
    // call of `_crossed` read them, though nothing crosses it.
    assert_eq!(
        cleared(&[away], &mut |_, _| Err("no words")),
        Err(Refusal::Raised("no words"))
    );
}

/// `count` wires of each of two nets on "m2", side by side down a column a
/// wire apart, each net's within reach of the other's next to it alone.
fn columns(count: i64) -> Vec<Metal<'static>> {
    (0..count)
        .flat_map(|k| {
            let y = k * 1000;
            [("a", 0), ("b", 600)].map(|(net, x)| Metal {
                layer: "m2",
                rect: Rect::new(x, y, x + 400, y + 400),
                net,
                relaxed_strip: false,
                layer_read: true,
                net_read: true,
            })
        })
        .collect()
}

/// The reads of a spacing of `a` against `b` on sky130A, `times` 2.
fn spacing_reads(shapes: &[Metal<'_>]) -> (Vec<String>, usize) {
    let tech = tech("sky130A");
    let statement = Spaced {
        a: vec!["a".to_owned()],
        b: vec!["b".to_owned()],
        times: 2,
    };
    READ.with(|r| r.set(0));
    let found = unspaced_nets(&tech, shapes, &[statement], &mut |_| {
        Ok::<_, Infallible>("spacing(\"a\", \"b\", times=2)".to_owned())
    })
    .map_err(raised)
    .expect("no refusal");
    (found, READ.with(Counted::get))
}

#[test]
fn a_spacing_reads_the_shapes_near_each_alone() {
    // Ten thousand shapes, each of a's beside one of b's 0.2 um apart,
    // less than sky130A's m2 spacing, 0.14 um, by 2 times: the sweep reads
    // each shape and the pairs that meet, not every pair, and the nearest
    // pair and the count are the Python's.
    let (found, read) = spacing_reads(&columns(5000));
    assert_eq!(
        found,
        [
            "spacing(\"a\", \"b\", times=2): a's m2 at (0, 0)-(0.4, 0.4) um and b's at (0.6, 0)-(1, \
          0.4) um are 0.2 um apart, less than 0.28 um, 2 times m2's least spacing (4999 more \
          pairs on m2)"
        ]
    );
    let (_, fewer) = spacing_reads(&columns(1250));
    assert!(read <= READ_PER_SHAPE * 10_000, "{read} read");
    assert!(
        read <= 6 * fewer,
        "{read} read of 10,000 shapes against {fewer} of 2,500"
    );
}

/// The most that the sweep may read for each shape: its start and end,
/// the nodes of the interval structure that each walks, about twice the
/// log of the shapes' ends, and its share of the pairs found.
const READ_PER_SHAPE: usize = 120;

/// `side` by `side` squares 132 um wide on m2, on a pitch of 150 um, a's
/// and b's as a chessboard's: each 18 um from its neighbours, far past any
/// spacing.
fn chessboard(side: i64) -> Vec<Metal<'static>> {
    (0..side * side)
        .map(|k| {
            let (i, j) = (k % side, k / side);
            let (x, y) = (i * 150_000, j * 150_000);
            Metal {
                layer: "m2",
                rect: Rect::new(x, y, x + 132_000, y + 132_000),
                net: if (i + j) % 2 == 0 { "a" } else { "b" },
                relaxed_strip: false,
                layer_read: true,
                net_read: true,
            }
        })
        .collect()
}

/// `count` crosses of a's, each a thin horizontal and a thin vertical
/// rectangle of one centre, and a square of b's in each cross's diagonal
/// quadrant, past any spacing of either arm: no pair near, where a tree of
/// bounds, whose every node holds both arms of its crosses, read them all.
fn crosses(count: i64) -> Vec<Metal<'static>> {
    let shape = |rect: Rect, net: &'static str| Metal {
        layer: "m2",
        rect,
        net,
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    };
    (0..count)
        .flat_map(|k| {
            let (x, y) = (k * 300_000, k * 300_000);
            [
                shape(Rect::new(x - 100_000, y - 50, x + 100_000, y + 50), "a"),
                shape(Rect::new(x - 50, y - 100_000, x + 50, y + 100_000), "a"),
                shape(Rect::new(x + 2000, y + 2000, x + 2100, y + 2100), "b"),
            ]
        })
        .collect()
}

#[test]
fn large_shapes_are_read_near_each_alone() {
    // Commit a4469038c's reviews: squares far larger than a grid's, each set's
    // interleaved with the other's, none too near; and crosses whose arms
    // tie a tree's sorts, against squares in their diagonal quadrants. The
    // sweep reads the shapes and the pairs whose boxes meet, so that four
    // times the shapes read about four times as much, with the sweep's log,
    // where every pair read sixteen times as much.
    for (what, small, large) in [
        ("chessboard", chessboard(32), chessboard(64)),
        ("crosses", crosses(512), crosses(2048)),
    ] {
        let (found, fewer) = spacing_reads(&small);
        let (more_found, read) = spacing_reads(&large);
        assert_eq!(found, Vec::<String>::new(), "{what}");
        assert_eq!(more_found, Vec::<String>::new(), "{what}");
        assert!(read <= READ_PER_SHAPE * large.len(), "{what}: {read} read");
        assert!(
            read <= 6 * fewer,
            "{what}: {read} read against {fewer} of a quarter"
        );
    }
}

#[test]
fn a_rail_of_overlapping_wide_rectangles_builds_no_pairs() {
    // Commit a4469038c: n rectangles of a rail, each overlapping every
    // other, all as wide as the width asks, which the check passes by
    // before any sweep, as the Python passed them by before any query; and
    // of the layer that a width names, the first, a wire, read alone.
    let tech = tech("sky130A");
    let rail = |n: i64| -> Vec<Metal<'static>> {
        (0..n)
            .map(|k| Metal {
                layer: "m2",
                rect: Rect::new(10 * k, 0, 10 * k + 100_000, 2000),
                net: "a",
                relaxed_strip: false,
                layer_read: true,
                net_read: true,
            })
            .collect()
    };
    for layers in [Vec::new(), vec!["m2".to_owned()]] {
        let statement = Widened {
            nets: vec!["a".to_owned()],
            nm: 400,
            layers: layers.clone(),
        };
        let mut reads = Vec::new();
        for n in [500, 2000] {
            READ.with(|r| r.set(0));
            let found = narrow_wires(
                &tech,
                &rail(n),
                std::slice::from_ref(&statement),
                &mut |_| Ok(()),
                &mut |_| Ok::<_, Infallible>("width".to_owned()),
            );
            assert_eq!(found.map_err(raised), Ok(Vec::new()), "{layers:?}");
            reads.push(READ.with(Counted::get));
        }
        assert!(
            reads[1] <= 100,
            "{layers:?}: {} read of 2,000 rectangles",
            reads[1]
        );
    }
}

#[test]
fn a_rectangle_past_the_first_wire_is_never_asked_of_its_cuts() {
    // Commit a4469038c's last re-check: n pads of two cuts each, then a wide wire of
    // no cuts, the first wire of the layer that the width names, then n
    // wide rectangles each over every pad's cuts. A rectangle that reaches
    // the pad check asks the cuts' corners of its own alone, so the wide
    // rectangles past the first wire are never asked; the Python scanned
    // every cut for each pad. The width is 200 nm, so that the pads are as
    // wide as it and its pass reads none of them: the wide rectangles meet
    // every pad, n² pairs for a sweep of whether they cover the pads, which
    // the Python's `covered` read lazily, a follow-up of commit a4469038c's.
    let tech = tech("sky130A");
    let cut = m1_to_m2(&tech);
    let pitch = cut.size_nm + cut.space_nm.max(cut.array_space_nm);
    fn shape(layer: &str, rect: Rect) -> Metal<'_> {
        Metal {
            layer,
            rect,
            net: "a",
            relaxed_strip: false,
            layer_read: true,
            net_read: true,
        }
    }
    let case = |n: i64| -> Vec<Metal<'_>> {
        let mut shapes = Vec::new();
        for k in 0..n {
            let x = k * 5000;
            for c in 0..2 {
                let x0 = x + c * pitch;
                shapes.push(shape(
                    &cut.name,
                    Rect::new(x0, 0, x0 + cut.size_nm, cut.size_nm),
                ));
            }
            let held = Rect::new(x, 0, x + pitch + cut.size_nm, cut.size_nm);
            shapes.push(shape("m2", held.grown(50, 50).expect("a pad")));
        }
        shapes.push(shape("m2", Rect::new(0, 10_000, 100_000, 12_000)));
        for k in 0..n {
            shapes.push(shape("m2", Rect::new(-1000 - k, -1000, n * 5000 + k, 1000)));
        }
        shapes
    };
    let statement = Widened {
        nets: vec!["a".to_owned()],
        nm: 200,
        layers: vec!["m2".to_owned()],
    };
    let mut reads = Vec::new();
    for n in [128, 512] {
        READ.with(|r| r.set(0));
        let found = narrow_wires(
            &tech,
            &case(n),
            std::slice::from_ref(&statement),
            &mut |_| Ok(()),
            &mut |_| Ok::<_, Infallible>("width".to_owned()),
        );
        assert_eq!(found.map_err(raised), Ok(Vec::new()));
        reads.push(READ.with(Counted::get));
    }
    assert!(
        reads[1] <= 5 * reads[0],
        "{} read of 512 pads against {} of 128",
        reads[1],
        reads[0]
    );
}

#[test]
fn a_wide_pads_cuts_are_grouped_by_those_near_each() {
    // A pad over an array of 2,000 cuts a pitch apart, one group: each cut
    // finds the earlier ones within its reach by the index, a few, where
    // the Python compared it with every cut of the groups before it, about
    // two million comparisons for each of the pad's two reads.
    let tech = tech("sky130A");
    let rule = m1_to_m2(&tech);
    let pitch = rule.size_nm + rule.space_nm.max(rule.array_space_nm);
    let mut shapes: Vec<Metal<'_>> = (0..2000)
        .map(|k| Metal {
            layer: &rule.name,
            rect: Rect::new(k * pitch, 0, k * pitch + rule.size_nm, rule.size_nm),
            net: "a",
            relaxed_strip: false,
            layer_read: true,
            net_read: true,
        })
        .collect();
    shapes.push(Metal {
        layer: "m2",
        // Within the cuts' enclosure by m2, 85 nm at its ends.
        rect: Rect::new(
            -50,
            -50,
            1999 * pitch + rule.size_nm + 50,
            rule.size_nm + 50,
        ),
        net: "a",
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    });
    let statement = Widened {
        nets: vec!["a".to_owned()],
        nm: 2000,
        layers: vec!["m2".to_owned()],
    };
    READ.with(|r| r.set(0));
    let found = narrow_wires(&tech, &shapes, &[statement], &mut |_| Ok(()), &mut |_| {
        Ok::<_, Infallible>("width(\"a\", 2000, layers=\"m2\")".to_owned())
    });
    // The pad holds its array, one group, so it is no wire, and the net has
    // none on m2 to size.
    assert_eq!(
        found.map_err(raised),
        Ok(vec![
            "width(\"a\", 2000, layers=\"m2\"): a has no wire on m2 to size".to_owned()
        ])
    );
    // The pad's sweeps read its 2,000 cuts and the pairs that meet, a few
    // for each, for each of the pad's two reads.
    assert!(
        READ.with(Counted::get) <= 2 * READ_PER_SHAPE * 2000,
        "{} read",
        READ.with(Counted::get)
    );
}
pub(super) fn spaced_cases() -> Vec<SpacedCase> {
    vec![
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("via4", (9010, 500, 9810, 1300), "vss", false),
                ("m3", (6130, 5110, 7130, 5310), "c", false),
                ("via4", (7210, 500, 8010, 1300), "vss", false),
                ("via4", (10810, 500, 11610, 1300), "vss", false),
                ("m4", (7110, 400, 13510, 1400), "vss", false),
                ("via4", (12610, 500, 13410, 1300), "vss", false),
            ],
            statements: &[
                (
                    &["b", "vdd"],
                    &["c", "vss"],
                    2,
                    "spacing((\"b\", \"vdd\"), (\"c\", \"vss\"), times=2)",
                ),
                (
                    &["a"],
                    &["c", "vss"],
                    2,
                    "spacing(\"a\", (\"c\", \"vss\"), times=2)",
                ),
            ],
            answer: Ok(&[
                "spacing((\"b\", \"vdd\"), (\"c\", \"vss\"), times=2): b and vdd have no metal on m2, m3, m4, m5 to keep apart",
                "spacing(\"a\", (\"c\", \"vss\"), times=2): a has no metal on m2, m3, m4, m5 to keep apart",
            ]),
        },
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("m1", (4960, 410, 5240, 810), "vss", false),
                ("m1", (3640, 2300, 3920, 2500), "a", false),
                ("m1", (3110, 6360, 3310, 7360), "b", false),
                ("m1", (1710, 2730, 1810, 3130), "a", false),
                ("m1", (4320, 4850, 4580, 5170), "b", false),
                ("m2", (4290, 4880, 4610, 5140), "b", false),
                ("m5", (2490, 3270, 2690, 3470), "a", false),
                ("via4", (7070, 7180, 7870, 7980), "b", false),
                ("m2", (7750, 5300, 7950, 5500), "vdd", false),
                ("m4", (5350, 1640, 5750, 2200), "c", false),
                ("m4", (5550, 1390, 5950, 1590), "vss", false),
                ("via3", (5740, 2560, 5940, 2760), "vdd", false),
                ("m4", (6880, 6990, 8060, 8170), "b", false),
                ("m3", (4940, 2360, 6140, 2960), "vdd", false),
                ("m5", (2930, 7780, 3730, 8340), "c", false),
                ("m5", (6670, 6330, 8270, 8830), "b", false),
                ("via1", (4375, 4935, 4525, 5085), "b", false),
                ("m1", (730, 1670, 2730, 1770), "vss", false),
                ("via3", (5140, 2560, 5340, 2760), "vdd", false),
                ("m4", (500, 3320, 700, 3600), "vdd", false),
            ],
            statements: &[(
                &["b", "vss"],
                &["vdd"],
                2,
                "spacing((\"b\", \"vss\"), \"vdd\", times=2)",
            )],
            answer: Ok(&[]),
        },
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("m4", (1480, 6790, 2660, 7970), "vdd", false),
                ("via1", (3210, 4700, 3360, 4850), "c", false),
                ("via4", (1670, 6980, 2470, 7780), "vdd", false),
                ("m5", (1450, 6900, 2250, 7100), "c", false),
                ("m5", (2780, 5510, 3060, 5710), "b", false),
                ("m5", (1270, 6130, 2870, 8630), "vdd", false),
                ("m3", (510, 5220, 610, 5620), "c", false),
                ("via1", (7430, 3460, 7580, 3610), "", false),
                ("m4", (6660, 6830, 6860, 7030), "c", false),
                ("via1", (7110, 3460, 7260, 3610), "", false),
                ("via1", (6790, 3460, 6940, 3610), "", false),
                ("via3", (6220, 50, 6420, 250), "vss", false),
                ("m2", (3110, 4600, 3460, 4950), "c", false),
                ("via2", (6220, 50, 6420, 250), "vss", false),
                ("m2", (6135, 10, 6505, 290), "vss", false),
                ("m1", (6590, 3260, 7780, 3810), "", false),
                ("m4", (5955, -15, 6685, 315), "vss", false),
                ("m5", (4970, 2450, 9970, 2850), "", false),
                ("m3", (6155, -225, 6485, 525), "vss", false),
                ("m2", (1570, 4450, 2370, 4650), "b", false),
            ],
            statements: &[
                (
                    &["b", "vss"],
                    &["c", "vdd"],
                    3,
                    "spacing((\"b\", \"vss\"), (\"c\", \"vdd\"), times=3)",
                ),
                (
                    &["a", "vdd"],
                    &["c"],
                    3,
                    "spacing((\"a\", \"vdd\"), \"c\", times=3)",
                ),
            ],
            answer: Ok(&[
                "spacing((\"b\", \"vss\"), (\"c\", \"vdd\"), times=3): b's m5 at (2.78, 5.51)-(3.06, 5.71) um and vdd's at (1.27, 6.13)-(2.87, 8.63) um are 0.42 um apart, less than 4.8 um, 3 times m5's least spacing (1 more pair on m5)",
                "spacing((\"a\", \"vdd\"), \"c\", times=3): vdd's m5 at (1.27, 6.13)-(2.87, 8.63) um and c's at (1.45, 6.9)-(2.25, 7.1) um are -0.97 um apart, less than 4.8 um, 3 times m5's least spacing",
            ]),
        },
        SpacedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m4", (1690, 4170, 2210, 4450), "c", false),
                ("m3", (2380, 600, 2660, 1120), "c", false),
                ("via4", (2040, 6880, 2300, 7140), "vss", false),
                ("m4", (4780, 6560, 5300, 6840), "", false),
                ("m3", (5240, 5690, 10240, 6090), "", false),
                ("via3", (3770, 4420, 4030, 4680), "b", false),
                ("m2", (2260, 720, 2780, 1000), "c", false),
                ("via2", (4540, 3420, 4800, 3680), "a", false),
                ("m2", (4410, 3410, 4930, 3690), "a", false),
                ("via3", (5030, 4420, 5290, 4680), "b", false),
                ("via3", (2380, 1950, 2640, 2210), "a", false),
                ("m4", (2690, 4770, 3490, 5770), "vdd", true),
                ("m5", (1730, 3670, 2170, 4950), "c", false),
                ("via3", (3140, 4420, 3400, 4680), "b", false),
                ("m5", (7420, 3830, 8220, 4630), "c", false),
                ("m4", (1020, 3860, 1820, 4160), "a", false),
                ("m5", (6270, 780, 8270, 1060), "b", false),
                ("via4", (1220, 6880, 1480, 7140), "vss", false),
                ("via2", (2390, 730, 2650, 990), "c", false),
                ("via1", (5830, 380, 6090, 640), "b", false),
                ("m3", (4530, 3290, 4810, 3810), "a", false),
                ("m4", (2250, 1940, 2770, 2220), "a", false),
                ("via3", (2390, 730, 2650, 990), "c", false),
                ("m4", (200, 6680, 3320, 7340), "vss", false),
                ("via3", (4540, 3420, 4800, 3680), "a", false),
                ("m1", (5830, 230, 6090, 790), "b", false),
                ("m4", (4410, 3410, 4930, 3690), "a", false),
                ("m2", (5700, 370, 6220, 650), "b", false),
                ("m5", (1790, 6750, 1890, 6950), "b", false),
                ("via4", (400, 6880, 660, 7140), "vss", false),
                ("via3", (4910, 6570, 5170, 6830), "", false),
                ("m2", (2880, 6750, 3680, 7550), "vss", false),
                ("via4", (2860, 6880, 3120, 7140), "vss", false),
                ("via3", (4400, 4420, 4660, 4680), "b", false),
                ("m4", (2260, 720, 2780, 1000), "c", false),
                ("m3", (4900, 6440, 5180, 6960), "", false),
                ("m1", (5880, 1050, 6880, 6050), "vdd", false),
                ("m1", (1480, 6430, 2040, 11430), "", false),
                ("m3", (2370, 1820, 2650, 2340), "a", false),
                ("via4", (2380, 1950, 2640, 2210), "a", false),
                ("via4", (1820, 4180, 2080, 4440), "c", false),
                ("m4", (3040, 4320, 5390, 4780), "b", false),
                ("m5", (2290, 1440, 2730, 2720), "a", false),
                ("m1", (3220, 7440, 3500, 7840), "vss", false),
            ],
            statements: &[(
                &["a", "vdd"],
                &["b"],
                2,
                "spacing((\"a\", \"vdd\"), \"b\", times=2)",
            )],
            answer: Ok(&[
                "spacing((\"a\", \"vdd\"), \"b\", times=2): vdd's m4 at (2.69, 4.77)-(3.49, 5.77) um and b's at (3.04, 4.32)-(5.39, 4.78) um are -0.01 um apart, less than 0.56 um, 2 times m4's least spacing",
            ]),
        },
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("via4", (2190, 6140, 2990, 6940), "a", false),
                ("m1", (4440, 3130, 4840, 3330), "c", false),
                ("m5", (1790, 5290, 3390, 7790), "a", false),
                ("m4", (2000, 5950, 3180, 7130), "a", false),
                ("m5", (7270, 3270, 7670, 3830), "vss", false),
            ],
            statements: &[(
                &["a", "b"],
                &["b", "b", "c"],
                1,
                "spacing((\"a\", \"b\"), (\"b\", \"b\", \"c\"), times=1)",
            )],
            answer: Ok(&[
                "spacing((\"a\", \"b\"), (\"b\", \"b\", \"c\"), times=1): b and b and c have no metal on m2, m3, m4, m5 to keep apart",
            ]),
        },
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("m1", (2960, 7890, 4960, 8190), "c", false),
                ("m3", (3730, 7640, 8730, 8200), "b", false),
                ("m1", (5190, 5000, 5990, 5280), "", false),
                ("m1", (4930, 7200, 5330, 8200), "vdd", false),
                ("m3", (1780, 830, 2340, 1030), "b", false),
                ("m2", (1255, 1920, 1625, 2200), "vdd", false),
                ("m3", (1275, 1685, 1605, 2435), "vdd", false),
                ("m3", (3090, 5590, 3370, 5790), "c", false),
                ("via3", (1340, 1960, 1540, 2160), "vdd", false),
                ("m5", (4940, 5530, 6540, 8030), "a", false),
                ("m2", (6990, 5930, 7190, 6210), "vdd", true),
                ("via4", (5340, 6380, 6140, 7180), "a", false),
                ("m5", (6540, 4900, 6940, 9900), "vdd", false),
                ("m3", (115, 7465, 445, 8195), "c", false),
                ("via3", (1990, 4970, 2190, 5170), "", false),
                ("m2", (1905, 4930, 2275, 5210), "", false),
                ("m4", (2520, 7430, 7520, 7630), "a", false),
                ("m4", (5280, 6080, 5380, 6280), "c", false),
                ("poly", (100, 100, 660, 2100), "a", false),
                ("m3", (1925, 4695, 2255, 5445), "", false),
                ("m2", (40, 110, 340, 5110), "", false),
                ("via2", (180, 7730, 380, 7930), "c", false),
                ("m9", (100, 100, 900, 500), "a", false),
                ("m4", (1075, 1895, 1805, 2225), "vdd", false),
                ("m5", (4980, 7420, 6980, 7520), "a", false),
                ("via2", (1340, 1960, 1540, 2160), "vdd", false),
                ("m2", (95, 7690, 465, 7970), "c", false),
                ("m4", (1725, 4905, 2455, 5235), "", false),
                ("m4", (5150, 6190, 6330, 7370), "a", false),
                ("via2", (1990, 4970, 2190, 5170), "", false),
            ],
            statements: &[],
            answer: Ok(&[]),
        },
        SpacedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via3", (4780, 5390, 5040, 5650), "c", false),
                ("via1", (5990, 7690, 6250, 7950), "vdd", false),
                ("m4", (4660, 6260, 4760, 8260), "b", false),
                ("via4", (100, 3280, 360, 3540), "", false),
                ("m3", (90, 3150, 370, 3670), "", false),
                ("m4", (5230, 250, 5750, 530), "vdd", false),
                ("m2", (7660, 3020, 8660, 3420), "b", false),
                ("via2", (4210, 4380, 4470, 4640), "b", false),
                ("m3", (5980, 7560, 6260, 8080), "vdd", false),
                ("via2", (4840, 4380, 5100, 4640), "b", false),
                ("via2", (5990, 7690, 6250, 7950), "vdd", false),
                ("m5", (5270, -250, 5710, 1030), "vdd", false),
                ("via2", (4420, 4790, 4680, 5050), "", false),
                ("via2", (3580, 4380, 3840, 4640), "b", false),
                ("m4", (7370, 2710, 7890, 2990), "c", false),
                ("via1", (920, 1680, 1180, 1940), "b", false),
                ("via2", (1870, 7990, 2130, 8250), "b", false),
                ("via1", (1740, 1680, 2000, 1940), "b", false),
                ("m2", (950, 7200, 1350, 7760), "a", false),
                ("m5", (7670, 1080, 7870, 2080), "vss", false),
                ("m3", (4770, 5260, 5050, 5780), "c", false),
                ("m2", (3690, 4690, 4780, 5150), "", false),
                ("m2", (720, 1480, 2200, 2140), "b", false),
                ("m5", (4690, 4880, 5130, 6160), "c", false),
                ("m5", (10, 2770, 450, 4050), "", false),
                ("via2", (2490, 7990, 2750, 8250), "b", false),
                ("m2", (7420, 1290, 8220, 1850), "vdd", false),
                ("m1", (5990, 7540, 6250, 8100), "vdd", false),
                ("m2", (5860, 7680, 6380, 7960), "vdd", false),
                ("via3", (100, 3280, 360, 3540), "", false),
                ("via2", (3790, 4790, 4050, 5050), "", false),
                ("m3", (3380, 4180, 5300, 4840), "b", false),
                ("via4", (4780, 5390, 5040, 5650), "c", false),
                ("m1", (5530, 4620, 6330, 4720), "b", false),
                ("m5", (7410, 2210, 7850, 3490), "c", false),
                ("m4", (-30, 3270, 490, 3550), "", false),
                ("m4", (4650, 5380, 5170, 5660), "c", false),
                ("via4", (7500, 2720, 7760, 2980), "c", false),
                ("m2", (1820, 7940, 4040, 8300), "b", false),
                ("via4", (5360, 260, 5620, 520), "vdd", false),
                ("m3", (5930, 7790, 6030, 7990), "b", false),
                ("via2", (3110, 7990, 3370, 8250), "b", false),
                ("via2", (3730, 7990, 3990, 8250), "b", false),
            ],
            statements: &[
                (
                    &["a", "vdd"],
                    &["b"],
                    2,
                    "spacing((\"a\", \"vdd\"), \"b\", times=2)",
                ),
                (
                    &["a", "b"],
                    &["b", "b", "c"],
                    -1,
                    "spacing((\"a\", \"b\"), (\"b\", \"b\", \"c\"), times=-1)",
                ),
            ],
            answer: Ok(&[
                "spacing((\"a\", \"vdd\"), \"b\", times=2): a's m2 at (0.95, 7.2)-(1.35, 7.76) um and b's at (1.82, 7.94)-(4.04, 8.3) um are 0.47 um apart, less than 0.56 um, 2 times m2's least spacing",
                "spacing((\"a\", \"vdd\"), \"b\", times=2): vdd's m3 at (5.98, 7.56)-(6.26, 8.08) um and b's at (5.93, 7.79)-(6.03, 7.99) um are -0.05 um apart, less than 0.56 um, 2 times m3's least spacing",
                "spacing((\"a\", \"b\"), (\"b\", \"b\", \"c\"), times=-1): b's m2 at (0.72, 1.48)-(2.2, 2.14) um and b's at (0.72, 1.48)-(2.2, 2.14) um are -0.66 um apart, less than -0.28 um, -1 times m2's least spacing (2 more pairs on m2)",
                "spacing((\"a\", \"b\"), (\"b\", \"b\", \"c\"), times=-1): b's m3 at (3.38, 4.18)-(5.3, 4.84) um and b's at (3.38, 4.18)-(5.3, 4.84) um are -0.66 um apart, less than -0.28 um, -1 times m3's least spacing",
            ]),
        },
        SpacedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m2", (5380, 710, 10380, 810), "b", false),
                ("m3", (780, 5100, 880, 7100), "a", false),
                ("via4", (3550, 1820, 3810, 2080), "a", false),
                ("m2", (1900, 2810, 4450, 3470), "vss", false),
                ("via4", (1910, 1820, 2170, 2080), "a", false),
                ("m5", (840, 7090, 1280, 8370), "vss", false),
                ("m3", (2650, 4640, 5570, 5100), "a", false),
                ("via2", (840, 7680, 1100, 7940), "c", false),
                ("m5", (1420, 4260, 2220, 5060), "vss", false),
                ("m9", (100, 100, 300, 900), "a", false),
                ("m3", (7400, 7500, 9400, 7780), "a", false),
                ("via4", (2730, 1820, 2990, 2080), "a", false),
                ("m3", (830, 7550, 1110, 8070), "c", false),
                ("m2", (7400, 7800, 7700, 9800), "vdd", false),
                ("via3", (4390, 4740, 4650, 5000), "a", false),
                ("m4", (710, 7670, 1230, 7950), "c", false),
                ("via4", (930, 7600, 1190, 7860), "vss", false),
                ("m4", (1410, 2250, 1710, 2450), "vss", false),
                ("via3", (5210, 4740, 5470, 5000), "a", false),
                ("via2", (3990, 3010, 4250, 3270), "vss", false),
                ("m3", (3690, 500, 3970, 1020), "", false),
                ("m2", (5740, 7400, 5940, 7600), "c", true),
                ("m2", (3570, 620, 4090, 900), "", false),
                ("via3", (3570, 4740, 3830, 5000), "a", false),
                ("via2", (2100, 3010, 2360, 3270), "vss", false),
                ("poly", (100, 100, 1100, 2100), "a", false),
                ("via3", (840, 7680, 1100, 7940), "c", false),
                ("m5", (3580, 3580, 3680, 8580), "vdd", false),
                ("m2", (710, 7670, 1230, 7950), "c", false),
                ("m4", (1800, 7660, 2600, 7940), "c", false),
                ("via2", (2730, 3010, 2990, 3270), "vss", false),
                ("via3", (2750, 4740, 3010, 5000), "a", false),
                ("via2", (3700, 630, 3960, 890), "", false),
                ("m4", (800, 7590, 1320, 7870), "vss", false),
                ("m1", (3240, 3920, 3440, 4200), "a", false),
                ("via2", (3360, 3010, 3620, 3270), "vss", false),
                ("m5", (6410, 4290, 7210, 4490), "vdd", false),
                ("m4", (7270, 4500, 7670, 4780), "b", false),
                ("m4", (1810, 1720, 3910, 2180), "a", false),
                ("m2", (5540, 4600, 6340, 4800), "c", false),
            ],
            statements: &[(
                &["a"],
                &["c", "vdd"],
                3,
                "spacing(\"a\", (\"c\", \"vdd\"), times=3)",
            )],
            answer: Ok(&[
                "spacing(\"a\", (\"c\", \"vdd\"), times=3): a's m3 at (0.78, 5.1)-(0.88, 7.1) um and c's at (0.83, 7.55)-(1.11, 8.07) um are 0.45 um apart, less than 0.84 um, 3 times m3's least spacing",
            ]),
        },
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("m2", (5215, 2730, 5585, 3010), "", false),
                ("m4", (5600, 6790, 6400, 7790), "vss", false),
                ("via1", (4300, 6740, 4450, 6890), "c", false),
                ("via1", (4680, 5450, 4830, 5600), "b", false),
                ("m3", (1845, 1995, 2175, 2725), "a", false),
                ("m4", (2380, 5400, 3560, 6580), "c", false),
                ("m1", (970, 3170, 1370, 3570), "a", false),
                ("m5", (7300, 1410, 7700, 1610), "vdd", false),
                ("m5", (7610, 5110, 7710, 5910), "b", false),
                ("m3", (5235, 2505, 5565, 3235), "", false),
                ("m5", (2170, 4740, 3770, 7240), "c", false),
                ("via1", (3970, 6740, 4120, 6890), "c", false),
                ("m1", (4210, 890, 5210, 1090), "vdd", false),
                ("m2", (5540, 2600, 5940, 2800), "", false),
                ("m2", (7150, 7420, 7250, 7820), "vss", false),
                ("m1", (4480, 5250, 5670, 5800), "b", false),
                ("via4", (2570, 5590, 3370, 6390), "c", false),
                ("m2", (1825, 2220, 2195, 2500), "a", false),
                ("via2", (5300, 2770, 5500, 2970), "", false),
                ("m2", (6460, 5850, 7750, 6100), "c", false),
                ("via1", (6510, 5900, 6660, 6050), "c", false),
                ("via1", (5320, 5450, 5470, 5600), "b", false),
                ("m4", (7610, 4670, 8410, 4970), "a", false),
                ("via2", (6030, 80, 6230, 280), "a", false),
                ("m1", (1770, 7610, 2070, 9610), "vss", false),
                ("m3", (2440, 650, 2840, 1450), "b", false),
                ("m4", (1630, 2500, 2430, 2900), "a", false),
                ("m5", (6390, 7460, 6790, 7740), "c", true),
                ("via1", (7030, 5900, 7180, 6050), "c", false),
                ("m4", (3350, 3580, 3630, 4380), "a", false),
                ("m1", (7930, 2070, 12930, 2870), "a", false),
                ("via1", (5000, 5450, 5150, 5600), "b", false),
                ("m3", (5965, -185, 6295, 545), "a", false),
                ("m1", (3770, 6540, 4980, 7090), "c", false),
                ("via1", (7550, 5900, 7700, 6050), "c", false),
                ("via2", (1910, 2260, 2110, 2460), "a", false),
                ("via1", (4630, 6740, 4780, 6890), "c", false),
                ("m2", (130, 6600, 1130, 7400), "vdd", false),
                ("m3", (4350, 840, 4550, 1640), "b", false),
                ("m1", (5130, 6810, 5330, 7810), "vdd", true),
                ("m2", (5945, 40, 6315, 320), "a", false),
            ],
            statements: &[(
                &["a", "b"],
                &["b", "b", "c"],
                0,
                "spacing((\"a\", \"b\"), (\"b\", \"b\", \"c\"), times=0)",
            )],
            answer: Ok(&[
                "spacing((\"a\", \"b\"), (\"b\", \"b\", \"c\"), times=0): b's m3 at (2.44, 0.65)-(2.84, 1.45) um and b's at (2.44, 0.65)-(2.84, 1.45) um are -0.4 um apart, less than 0 um, 0 times m3's least spacing (1 more pair on m3)",
                "spacing((\"a\", \"b\"), (\"b\", \"b\", \"c\"), times=0): b's m5 at (7.61, 5.11)-(7.71, 5.91) um and b's at (7.61, 5.11)-(7.71, 5.91) um are -0.1 um apart, less than 0 um, 0 times m5's least spacing",
            ]),
        },
        SpacedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m2", (5180, 2100, 5700, 2380), "vss", false),
                ("via3", (1420, 2990, 1680, 3250), "vdd", false),
                ("via2", (1420, 2990, 1680, 3250), "vdd", false),
                ("via4", (3410, 3280, 3670, 3540), "a", false),
                ("m4", (2690, 3180, 3770, 3640), "a", false),
                ("m4", (1290, 2980, 1810, 3260), "vdd", false),
                ("via2", (5310, 2110, 5570, 2370), "vss", false),
                ("via3", (5310, 2110, 5570, 2370), "vss", false),
                ("m2", (1290, 2980, 1810, 3260), "vdd", false),
                ("m3", (5300, 1980, 5580, 2500), "vss", false),
                ("m4", (5180, 2100, 5700, 2380), "vss", false),
                ("m3", (1410, 2860, 1690, 3380), "vdd", false),
                ("via4", (2790, 3280, 3050, 3540), "a", false),
            ],
            statements: &[
                (
                    &["b", "vdd"],
                    &["c"],
                    2,
                    "spacing((\"b\", \"vdd\"), \"c\", times=2)",
                ),
                (
                    &["a", "b"],
                    &["c", "vdd"],
                    2,
                    "spacing((\"a\", \"b\"), (\"c\", \"vdd\"), times=2)",
                ),
            ],
            answer: Ok(&[
                "spacing((\"b\", \"vdd\"), \"c\", times=2): c has no metal on m2, m3, m4, m5 to keep apart",
            ]),
        },
        SpacedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m4", (6850, 3690, 7410, 4090), "b", true),
                ("via1", (290, 2400, 550, 2660), "vss", false),
                ("m3", (4920, 2220, 5200, 2740), "", false),
                ("m1", (260, 1840, 5260, 2240), "a", false),
                ("via2", (4030, 7160, 4290, 7420), "c", false),
                ("m3", (3160, 7110, 5980, 7470), "c", false),
                ("m1", (90, 2200, 3210, 2860), "vss", false),
                ("via1", (1110, 2400, 1370, 2660), "vss", false),
                ("via2", (5670, 7160, 5930, 7420), "c", false),
                ("via2", (4930, 2350, 5190, 2610), "", false),
                ("via2", (3210, 7160, 3470, 7420), "c", false),
                ("m2", (4800, 2340, 5320, 2620), "", false),
                ("via1", (1930, 2400, 2190, 2660), "vss", false),
                ("via2", (4850, 7160, 5110, 7420), "c", false),
                ("via1", (2750, 2400, 3010, 2660), "vss", false),
            ],
            statements: &[(&["b"], &["c"], 2, "spacing(\"b\", \"c\", times=2)")],
            answer: Ok(&[
                "spacing(\"b\", \"c\", times=2): b and c have metal on no layer alike (m4, against m3), so it keeps nothing apart",
            ]),
        },
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("via3", (6950, 2860, 7150, 3060), "c", false),
                ("m3", (2245, 7235, 2575, 7965), "vss", false),
                ("via4", (4290, 5610, 5090, 6410), "vss", false),
                ("m2", (2225, 7460, 2595, 7740), "vss", false),
                ("via4", (8060, 5670, 8860, 6470), "vdd", false),
                ("m2", (6790, 3530, 8790, 4530), "c", false),
                ("m4", (6685, 2795, 7415, 3125), "c", false),
                ("m5", (70, 1310, 1670, 3810), "", false),
                ("m4", (4790, 5620, 8910, 6520), "vdd", false),
                ("m4", (4100, 5420, 5280, 6600), "vss", false),
                ("m5", (530, 3340, 1730, 4540), "vss", false),
                ("via2", (2310, 7500, 2510, 7700), "vss", false),
                ("m3", (7310, 780, 7870, 5780), "c", false),
                ("m4", (160, 2530, 1340, 3710), "b", false),
                ("m3", (1600, 2220, 2200, 2820), "c", false),
                ("via1", (5670, 2590, 5820, 2740), "b", false),
                ("m3", (2330, 7030, 2530, 7330), "b", false),
                ("via1", (5990, 2590, 6140, 2740), "b", false),
                ("m4", (6060, 7390, 8060, 7690), "", false),
                ("via4", (350, 2720, 1150, 3520), "b", false),
                ("m5", (-50, 1870, 1550, 4370), "b", false),
                ("via4", (730, 3540, 1530, 4340), "vss", false),
                ("via2", (1800, 2420, 2000, 2620), "c", false),
                ("m5", (3890, 4760, 5490, 7260), "vss", false),
                ("via4", (4840, 5670, 5640, 6470), "vdd", false),
                ("m3", (6890, 2585, 7210, 3335), "c", false),
                ("via1", (6310, 2590, 6460, 2740), "b", false),
                ("m5", (3550, 4870, 3750, 5270), "", false),
                ("via4", (6450, 5670, 7250, 6470), "vdd", false),
                ("m5", (1410, 580, 1710, 1380), "a", true),
                ("m2", (5570, 2490, 6560, 2840), "b", false),
                ("via4", (470, 2160, 1270, 2960), "", false),
                ("m4", (280, 1970, 1460, 3150), "", false),
            ],
            statements: &[(
                &["a", "vss"],
                &["c", "vdd"],
                3,
                "spacing((\"a\", \"vss\"), (\"c\", \"vdd\"), times=3)",
            )],
            answer: Ok(&[
                "spacing((\"a\", \"vss\"), (\"c\", \"vdd\"), times=3): vss's m4 at (4.1, 5.42)-(5.28, 6.6) um and vdd's at (4.79, 5.62)-(8.91, 6.52) um are -0.49 um apart, less than 0.9 um, 3 times m4's least spacing",
            ]),
        },
        SpacedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via4", (3790, 5670, 4050, 5930), "b", false),
                ("m4", (4120, 1060, 4920, 1360), "c", false),
                ("m5", (2880, 950, 3680, 1150), "a", false),
                ("m3", (3780, 5540, 4060, 6060), "b", false),
                ("m2", (5200, 400, 5720, 680), "vdd", false),
                ("m5", (3700, 5160, 4140, 6440), "b", false),
                ("via4", (8020, 1890, 8280, 2150), "", false),
                ("m2", (4510, 520, 5170, 1180), "vdd", false),
                ("via2", (5330, 410, 5590, 670), "vdd", false),
                ("m4", (3660, 5660, 4180, 5940), "b", false),
                ("via1", (4710, 720, 4970, 980), "vdd", false),
                ("via3", (5330, 410, 5590, 670), "vdd", false),
                ("via3", (3790, 5670, 4050, 5930), "b", false),
                ("m3", (5320, 280, 5600, 800), "vdd", false),
                ("m5", (7570, 2090, 7850, 7090), "", false),
                ("via4", (7400, 1890, 7660, 2150), "", false),
                ("m1", (600, 880, 900, 1080), "", false),
                ("m5", (7200, 1690, 9100, 2350), "", false),
                ("m4", (5200, 400, 5720, 680), "vdd", false),
                ("via4", (8640, 1890, 8900, 2150), "", false),
                ("m3", (4940, 6080, 6940, 6360), "vdd", false),
            ],
            statements: &[(
                &["a"],
                &["c", "vdd"],
                2,
                "spacing(\"a\", (\"c\", \"vdd\"), times=2)",
            )],
            answer: Ok(&[
                "spacing(\"a\", (\"c\", \"vdd\"), times=2): a and c and vdd have metal on no layer alike (m5, against m2, m3, m4), so it keeps nothing apart",
            ]),
        },
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("via4", (5660, 4020, 6460, 4820), "c", false),
                ("via2", (3420, 5700, 3620, 5900), "b", false),
                ("m5", (420, 3710, 1220, 5710), "c", true),
                ("m2", (3335, 5660, 3705, 5940), "b", false),
                ("m5", (3440, 3730, 3720, 4530), "vdd", false),
                ("m4", (2030, 2430, 3210, 3610), "b", false),
                ("m5", (1820, 1770, 3420, 4270), "b", false),
                ("m4", (1960, 3920, 6560, 4920), "c", false),
                ("m3", (3355, 5435, 3685, 6165), "b", false),
                ("m5", (1480, 3120, 3080, 5620), "", false),
                ("m2", (3020, 5930, 3340, 6190), "a", false),
                ("via4", (2060, 4020, 2860, 4820), "c", false),
                ("m4", (1690, 3780, 2870, 4960), "", false),
                ("via4", (3860, 4020, 4660, 4820), "c", false),
                ("m4", (2370, 3160, 2570, 3960), "c", false),
                ("via1", (3105, 5985, 3255, 6135), "a", false),
                ("via4", (1880, 3970, 2680, 4770), "", false),
                ("m1", (3050, 5900, 3310, 6220), "a", false),
                ("via4", (2220, 2620, 3020, 3420), "b", false),
            ],
            statements: &[(
                &["a", "c"],
                &["vdd", "vss"],
                3,
                "spacing((\"a\", \"c\"), (\"vdd\", \"vss\"), times=3)",
            )],
            answer: Ok(&[
                "spacing((\"a\", \"c\"), (\"vdd\", \"vss\"), times=3): c's m5 at (0.42, 3.71)-(1.22, 5.71) um and vdd's at (3.44, 3.73)-(3.72, 4.53) um are 2.22 um apart, less than 4.8 um, 3 times m5's least spacing",
            ]),
        },
        SpacedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m4", (5570, 240, 6090, 520), "c", false),
                ("m1", (2380, 5140, 2640, 5700), "c", false),
                ("m2", (2250, 5280, 2770, 5560), "c", false),
                ("via3", (5700, 250, 5960, 510), "c", false),
                ("m2", (2620, 80, 3180, 880), "vss", false),
                ("m5", (820, 1510, 2820, 1610), "b", false),
                ("m3", (5690, 120, 5970, 640), "c", false),
                ("m2", (7570, 3580, 9570, 4380), "vss", true),
                ("via1", (2380, 5290, 2640, 5550), "c", false),
                ("m3", (6790, 7850, 7070, 12850), "b", false),
                ("m1", (870, 5700, 1070, 6500), "b", false),
            ],
            statements: &[
                (
                    &["a", "vss"],
                    &["b", "vdd"],
                    2,
                    "spacing((\"a\", \"vss\"), (\"b\", \"vdd\"), times=2)",
                ),
                (&["b"], &["vdd"], 3, "spacing(\"b\", \"vdd\", times=3)"),
            ],
            answer: Ok(&[
                "spacing((\"a\", \"vss\"), (\"b\", \"vdd\"), times=2): a and vss and b and vdd have metal on no layer alike (m2, against m3, m5), so it keeps nothing apart",
                "spacing(\"b\", \"vdd\", times=3): vdd has no metal on m2, m3, m4, m5 to keep apart",
            ]),
        },
        SpacedCase {
            pdk: "sky130A",
            shapes: &[
                ("via4", (1610, 1430, 2410, 2230), "", false),
                ("m4", (1410, 1230, 4210, 2430), "", false),
                ("m5", (4810, 2660, 5010, 3660), "vss", false),
                ("via4", (3210, 1430, 4010, 2230), "", false),
            ],
            statements: &[(
                &["a", "c"],
                &["b", "vdd"],
                3,
                "spacing((\"a\", \"c\"), (\"b\", \"vdd\"), times=3)",
            )],
            answer: Ok(&[
                "spacing((\"a\", \"c\"), (\"b\", \"vdd\"), times=3): a and c have no metal on m2, m3, m4, m5 to keep apart",
                "spacing((\"a\", \"c\"), (\"b\", \"vdd\"), times=3): b and vdd have no metal on m2, m3, m4, m5 to keep apart",
            ]),
        },
    ]
}

pub(super) fn widened_cases() -> Vec<WidenedCase> {
    vec![
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m3", (2290, 4260, 2570, 9260), "", false),
                ("m3", (2930, 3250, 3330, 3550), "a", false),
                ("m1", (6990, 2360, 7790, 7360), "vdd", false),
                ("m4", (6240, 2730, 6800, 4730), "vdd", false),
                ("via1", (8140, 3250, 8400, 3510), "c", false),
                ("via1", (7510, 3250, 7770, 3510), "c", false),
                ("m2", (4840, 3730, 6320, 4390), "c", false),
                ("m1", (7170, 2780, 7430, 3340), "c", false),
                ("m2", (6150, 3150, 8500, 3610), "c", false),
                ("m2", (7040, 2920, 7560, 3200), "c", false),
                ("m3", (6050, 7050, 6250, 9050), "vss", true),
                ("via1", (7170, 2930, 7430, 3190), "c", false),
                ("via1", (5130, 1920, 5390, 2180), "vss", false),
                ("via1", (6880, 3250, 7140, 3510), "c", false),
                ("via1", (6250, 3250, 6510, 3510), "c", false),
                ("via1", (4310, 1920, 4570, 2180), "vss", false),
                ("m2", (330, 7330, 1130, 7630), "vdd", false),
                ("m5", (1290, 4600, 3290, 4880), "vss", false),
                ("m4", (3980, 7290, 4500, 7570), "c", false),
                ("via2", (5040, 3930, 5300, 4190), "c", false),
                ("via1", (5950, 1920, 6210, 2180), "vss", false),
                ("m2", (4260, 1870, 7080, 2230), "vss", false),
                ("via2", (5860, 3930, 6120, 4190), "c", false),
                ("m1", (400, 4740, 800, 4840), "", false),
                ("m1", (3410, 6770, 3610, 7770), "vss", false),
                ("via3", (4110, 7300, 4370, 7560), "c", false),
                ("m3", (4100, 7170, 4380, 7690), "c", false),
                ("via1", (6770, 1920, 7030, 2180), "vss", false),
            ],
            statements: &[
                (
                    &["a"],
                    400,
                    &["m2", "m3"],
                    "width(\"a\", 400, layers=(\"m2\", \"m3\"))",
                ),
                (
                    &["b", "c"],
                    1000,
                    &["m3", "m4"],
                    "width((\"b\", \"c\"), 1000, layers=(\"m3\", \"m4\"))",
                ),
            ],
            answer: Ok(&[
                "width(\"a\", 400, layers=(\"m2\", \"m3\")): a has no metal on m2 to size",
                "width(\"a\", 400, layers=(\"m2\", \"m3\")): a has no wire on m2, m3 to size",
                "width((\"b\", \"c\"), 1000, layers=(\"m3\", \"m4\")): b has no metal on m3, m4 to size",
                "width((\"b\", \"c\"), 1000, layers=(\"m3\", \"m4\")): c has no wire on m3, m4 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("m3", (2680, 4270, 3080, 6270), "a", false),
                ("m3", (6450, 360, 6850, 1160), "", false),
                ("m3", (5085, 95, 5415, 825), "b", false),
                ("m1", (2300, 10, 2560, 330), "", false),
                ("m2", (3020, 4660, 3820, 5460), "b", false),
                ("m4", (3320, 4820, 4500, 6000), "vdd", false),
                ("m4", (4800, 2390, 5080, 7390), "vdd", false),
                ("m2", (2270, 40, 2590, 300), "", false),
                ("m5", (2370, 6550, 2770, 6750), "vss", false),
                ("via4", (1450, 4790, 2250, 5590), "b", false),
                ("m1", (4120, 4660, 4920, 5220), "a", false),
                ("via1", (2355, 95, 2505, 245), "", false),
                ("m4", (1260, 4600, 2440, 5780), "b", false),
                ("m4", (7300, 4890, 8300, 5690), "vdd", false),
                ("m5", (3110, 4160, 4710, 6660), "vdd", false),
                ("m3", (3750, 5035, 4070, 5785), "vdd", false),
                ("m2", (5065, 320, 5435, 600), "b", false),
                ("via3", (3810, 5310, 4010, 5510), "vdd", false),
                ("m1", (6060, 4110, 6860, 4390), "a", false),
                ("m4", (5985, 6205, 6715, 6535), "a", false),
                ("via4", (3510, 5010, 4310, 5810), "vdd", false),
                ("m5", (1050, 3940, 2650, 6440), "b", false),
                ("via2", (5150, 360, 5350, 560), "b", false),
                ("m3", (6185, 5995, 6515, 6745), "a", false),
                ("m5", (6950, 4830, 7750, 5030), "b", false),
                ("m2", (6165, 6230, 6535, 6510), "a", false),
                ("m4", (5350, 5100, 5450, 5900), "vss", false),
                ("m5", (1360, 2970, 2160, 3530), "", false),
                ("via2", (6250, 6270, 6450, 6470), "a", false),
                ("via3", (6250, 6270, 6450, 6470), "a", false),
                ("m5", (4040, 1650, 4840, 1930), "", false),
            ],
            statements: &[
                (&["a"], 1000, &[], "width(\"a\", 1000)"),
                (
                    &["a", "a", "b"],
                    400,
                    &["m9"],
                    "width((\"a\", \"a\", \"b\"), 400, layers=\"m9\")",
                ),
            ],
            answer: Ok(&[
                "width(\"a\", 1000): a's m3 at (2.68, 4.27)-(3.08, 6.27) um is 0.4 um wide, less than 1 um",
                "width((\"a\", \"a\", \"b\"), 400, layers=\"m9\"): a has no metal on m9 to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=\"m9\"): a has no metal on m9 to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=\"m9\"): b has no metal on m9 to size",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via4", (4290, 5710, 4550, 5970), "vss", false),
                ("m5", (3650, 4410, 8650, 5210), "b", false),
                ("m4", (3550, 930, 4070, 1210), "vdd", false),
                ("m4", (1380, 4420, 1780, 4620), "vdd", false),
                ("m4", (6230, 7690, 8230, 8250), "b", false),
                ("via3", (3680, 940, 3940, 1200), "vdd", false),
                ("m5", (3590, 430, 4030, 1710), "vdd", false),
                ("poly", (100, 100, 300, 300), "a", false),
                ("via1", (9270, 3140, 9530, 3400), "b", false),
                ("via1", (8010, 3140, 8270, 3400), "b", false),
                ("m5", (1440, 6110, 1880, 7390), "a", false),
                ("m2", (1810, 1710, 2610, 1910), "a", false),
                ("via2", (3880, 440, 4140, 700), "vss", false),
                ("m9", (100, 100, 660, 2100), "a", false),
                ("via2", (3250, 440, 3510, 700), "vss", false),
                ("m2", (400, 2420, 600, 2700), "", false),
                ("m4", (4160, 5700, 4680, 5980), "vss", false),
                ("via1", (8640, 3140, 8900, 3400), "b", false),
                ("via4", (1530, 6620, 1790, 6880), "a", false),
                ("via2", (4510, 440, 4770, 700), "vss", false),
                ("m1", (7280, 3040, 9630, 3500), "b", false),
                ("via4", (3680, 940, 3940, 1200), "vdd", false),
                ("m3", (3670, 810, 3950, 1330), "vdd", false),
                ("m5", (4200, 5200, 4640, 6480), "vss", false),
                ("via1", (7380, 3140, 7640, 3400), "b", false),
                ("m4", (1400, 6610, 1920, 6890), "a", false),
                ("m3", (3200, 390, 4820, 750), "vss", false),
            ],
            statements: &[
                (&["c"], 400, &[], "width(\"c\", 400)"),
                (
                    &["c"],
                    1000,
                    &["m3", "m5"],
                    "width(\"c\", 1000, layers=(\"m3\", \"m5\"))",
                ),
            ],
            answer: Ok(&[
                "width(\"c\", 400): c has no metal on m2, m3, m4, m5 to size",
                "width(\"c\", 1000, layers=(\"m3\", \"m5\")): c has no metal on m3, m5 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("m3", (7610, 580, 9110, 880), "c", false),
                ("m5", (5830, 1960, 7430, 4460), "", false),
                ("m4", (6040, 2620, 7220, 3800), "", false),
                ("via3", (8260, 630, 8460, 830), "c", false),
                ("via4", (6230, 2810, 7030, 3610), "", false),
                ("via3", (8860, 630, 9060, 830), "c", false),
                ("m5", (2570, 4790, 3370, 5590), "c", false),
                ("via3", (7660, 630, 7860, 830), "c", false),
                ("m3", (5600, 10, 7600, 290), "vdd", false),
                ("m2", (2980, 4380, 3380, 4940), "vdd", false),
            ],
            statements: &[(&["vss"], 400, &["m3"], "width(\"vss\", 400, layers=\"m3\")")],
            answer: Ok(&["width(\"vss\", 400, layers=\"m3\"): vss has no metal on m3 to size"]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m3", (410, 4280, 690, 4800), "", false),
                ("m5", (2300, 3000, 2860, 3400), "", false),
                ("m3", (2660, 6720, 7660, 7120), "vss", false),
                ("m5", (2430, 5680, 2630, 10680), "vdd", false),
                ("via4", (570, 2420, 830, 2680), "vdd", false),
                ("m3", (6350, 7290, 6450, 8090), "b", false),
                ("m4", (7830, 2590, 8390, 2790), "vdd", false),
                ("m3", (7790, 2720, 8070, 3240), "vdd", false),
                ("m3", (3990, 7070, 4390, 8070), "a", false),
                ("m5", (330, 3900, 770, 5180), "", false),
                ("via4", (4330, 1150, 4590, 1410), "c", false),
                ("via4", (2460, 2420, 2720, 2680), "vdd", false),
                ("via4", (1830, 2420, 2090, 2680), "vdd", false),
                ("via4", (2510, 3640, 2770, 3900), "", false),
                ("m4", (520, 2370, 2770, 2730), "vdd", false),
                ("via3", (420, 4410, 680, 4670), "", false),
                ("m3", (5470, 4480, 5750, 5000), "a", false),
                ("m2", (3550, 1330, 4550, 1530), "c", false),
                ("via4", (4950, 3340, 5210, 3600), "b", false),
                ("m2", (5350, 4600, 5870, 4880), "a", false),
                ("m4", (7670, 2840, 8190, 3120), "vdd", false),
                ("m2", (5340, 7000, 5540, 9000), "b", false),
                ("m3", (5480, 2720, 5760, 7720), "a", false),
                ("via4", (5570, 3340, 5830, 3600), "b", false),
                ("m4", (2380, 3630, 2900, 3910), "", false),
                ("via4", (4950, 1150, 5210, 1410), "c", false),
                ("via4", (5830, 7360, 6090, 7620), "b", false),
                ("via4", (420, 4410, 680, 4670), "", false),
                ("m4", (4280, 1100, 5260, 1460), "c", false),
                ("m4", (290, 4400, 810, 4680), "", false),
                ("m3", (3790, 2100, 4590, 2500), "", false),
                ("m3", (2180, 3840, 2380, 3940), "", false),
                ("via4", (1200, 2420, 1460, 2680), "vdd", false),
                ("m4", (6940, 6400, 11940, 6680), "b", false),
                ("m5", (2420, 3130, 2860, 4410), "", false),
                ("via2", (5480, 4610, 5740, 4870), "a", false),
                ("m5", (7930, 1800, 12930, 2600), "b", false),
                ("m4", (5700, 7350, 6220, 7630), "b", false),
                ("m4", (5250, 3790, 10250, 4790), "c", false),
                ("m5", (4900, 3290, 5880, 3650), "b", false),
                ("m3", (6340, 3400, 11340, 3680), "a", false),
                ("m5", (5740, 6850, 6180, 8130), "b", false),
                ("via3", (7800, 2850, 8060, 3110), "vdd", false),
            ],
            statements: &[(&["b", "vss"], 1000, &[], "width((\"b\", \"vss\"), 1000)")],
            answer: Ok(&[
                "width((\"b\", \"vss\"), 1000): b's m2 at (5.34, 7)-(5.54, 9) um is 0.2 um wide, less than 1 um",
                "width((\"b\", \"vss\"), 1000): b's m3 at (6.35, 7.29)-(6.45, 8.09) um is 0.1 um wide, less than 1 um",
                "width((\"b\", \"vss\"), 1000): b's m4 at (6.94, 6.4)-(11.94, 6.68) um is 0.28 um wide, less than 1 um",
                "width((\"b\", \"vss\"), 1000): b's m5 at (7.93, 1.8)-(12.93, 2.6) um is 0.8 um wide, less than 1 um",
                "width((\"b\", \"vss\"), 1000): vss's m3 at (2.66, 6.72)-(7.66, 7.12) um is 0.4 um wide, less than 1 um",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via4", (4420, 1280, 4680, 1540), "a", false),
                ("m2", (7520, 6100, 7720, 6900), "c", false),
                ("m1", (7190, 1930, 7590, 2490), "c", true),
                ("m1", (6280, 6650, 7080, 7050), "vss", false),
                ("via4", (3180, 1280, 3440, 1540), "a", false),
                ("m3", (260, 330, 540, 850), "c", false),
                ("m4", (140, 450, 660, 730), "c", false),
                ("m2", (3680, 2530, 3880, 2810), "vdd", false),
                ("via3", (270, 460, 530, 720), "c", false),
                ("m1", (6120, 4630, 6420, 5030), "b", true),
                ("m3", (5660, 20, 6660, 220), "c", false),
                ("m3", (4940, 3290, 5500, 5290), "", false),
                ("m2", (140, 450, 660, 730), "c", false),
                ("m4", (5320, 1060, 5620, 6060), "c", false),
                ("m5", (6220, 6660, 6620, 7460), "c", false),
                ("m4", (7730, 5970, 8130, 10970), "", false),
                ("m2", (6260, 7940, 6560, 12940), "vdd", false),
                ("m5", (3080, 1180, 4780, 1640), "a", false),
                ("via4", (3800, 1280, 4060, 1540), "a", false),
                ("via2", (270, 460, 530, 720), "c", false),
            ],
            statements: &[
                (&["a", "c"], 280, &[], "width((\"a\", \"c\"), 280)"),
                (
                    &["a"],
                    280,
                    &["m3", "m4"],
                    "width(\"a\", 280, layers=(\"m3\", \"m4\"))",
                ),
            ],
            answer: Ok(&[
                "width((\"a\", \"c\"), 280): c's m2 at (7.52, 6.1)-(7.72, 6.9) um is 0.2 um wide, less than 0.28 um",
                "width((\"a\", \"c\"), 280): c's m3 at (5.66, 0.02)-(6.66, 0.22) um is 0.2 um wide, less than 0.28 um",
                "width(\"a\", 280, layers=(\"m3\", \"m4\")): a has no metal on m3, m4 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("via2", (1160, 1660, 1360, 1860), "a", false),
                ("m4", (3565, 6335, 4295, 6665), "b", false),
                ("via2", (2470, 4510, 2670, 4710), "c", false),
                ("via3", (6660, 60, 6860, 260), "vss", false),
                ("m4", (6690, 6460, 6890, 6560), "c", false),
                ("via1", (7775, 1555, 7925, 1705), "b", false),
                ("via2", (3320, 6860, 3520, 7060), "", false),
                ("m4", (6395, -5, 7125, 325), "vss", false),
                ("m5", (2410, 6540, 2610, 7100), "a", false),
                ("via1", (940, 4100, 1090, 4250), "b", false),
                ("m4", (2560, 1710, 3740, 2890), "a", false),
                ("via2", (6960, 4470, 7160, 4670), "vss", false),
                ("via4", (5960, 5940, 6760, 6740), "b", false),
                ("m2", (7690, 1500, 8010, 1760), "b", false),
                ("m3", (2670, 7590, 3470, 8390), "vss", false),
                ("via1", (5260, 6390, 5410, 6540), "", false),
                ("m4", (6500, 3370, 7680, 4550), "b", false),
                ("m3", (660, 1560, 2260, 1960), "a", false),
                ("m2", (3745, 6360, 4115, 6640), "b", false),
                ("via2", (3830, 6400, 4030, 6600), "b", false),
                ("m5", (4790, 1560, 4990, 1840), "vdd", false),
                ("m4", (5760, 3700, 6160, 3980), "c", false),
                ("via3", (3500, 3630, 3700, 3830), "", false),
                ("m1", (1880, 7400, 2280, 7800), "vss", false),
                ("via2", (7170, 7250, 7370, 7450), "vss", false),
                ("m2", (580, 2790, 5580, 2890), "b", true),
                ("via3", (3090, 3630, 3290, 3830), "", false),
                ("m4", (6150, 5120, 6550, 5400), "vss", false),
                ("via3", (2470, 4510, 2670, 4710), "c", false),
                ("via1", (1260, 4100, 1410, 4250), "b", false),
                ("m1", (7590, 2330, 7690, 4330), "b", false),
                ("via2", (1960, 1660, 2160, 1860), "a", false),
                ("via4", (2750, 1900, 3550, 2700), "a", false),
                ("m5", (2350, 1050, 3950, 3550), "a", false),
                ("m2", (2385, 4470, 2755, 4750), "c", false),
                ("via1", (5580, 6390, 5730, 6540), "", false),
                ("via2", (3720, 6860, 3920, 7060), "", false),
                ("via2", (760, 1660, 960, 1860), "a", false),
                ("via2", (5970, 7250, 6170, 7450), "vss", false),
                ("m1", (7320, 7350, 8320, 7550), "", false),
                ("m2", (5210, 6340, 5780, 6590), "", false),
                ("m4", (5110, 2480, 5910, 3480), "vss", false),
                ("m5", (6290, 2710, 7890, 5210), "b", false),
                ("m3", (3765, 6125, 4095, 6875), "b", false),
                ("via4", (6690, 3560, 7490, 4360), "b", false),
                ("via3", (3910, 3630, 4110, 3830), "", false),
                ("m2", (6875, 4430, 7245, 4710), "vss", false),
                ("via2", (1560, 1660, 1760, 1860), "a", false),
                ("m5", (4130, 3220, 9130, 4020), "c", false),
                ("m3", (2405, 4235, 2735, 4985), "c", false),
                ("m3", (3800, 6270, 4200, 6830), "b", false),
                ("via3", (3830, 6400, 4030, 6600), "b", false),
                ("m1", (7720, 1470, 7980, 1790), "b", false),
                ("m1", (1120, 2130, 1520, 2930), "c", false),
                ("via1", (1580, 4100, 1730, 4250), "b", false),
                ("m2", (3270, 6810, 3970, 7110), "", false),
                ("m3", (5920, 7200, 7420, 7500), "vss", false),
                ("m4", (5770, 5750, 6950, 6930), "b", false),
                ("m3", (6895, 4205, 7225, 4935), "vss", false),
                ("m2", (840, 4000, 1830, 4350), "b", false),
                ("m4", (2630, 3580, 4160, 3880), "", false),
                ("via2", (6570, 7250, 6770, 7450), "vss", false),
                ("via3", (2680, 3630, 2880, 3830), "", false),
                ("m3", (6600, -215, 6920, 535), "vss", false),
                ("m4", (2205, 4445, 2935, 4775), "c", false),
                ("m5", (5560, 5090, 7160, 7590), "b", false),
            ],
            statements: &[
                (&["c"], 400, &[], "width(\"c\", 400)"),
                (
                    &["b", "c"],
                    1000,
                    &["m2"],
                    "width((\"b\", \"c\"), 1000, layers=\"m2\")",
                ),
            ],
            answer: Ok(&[
                "width((\"b\", \"c\"), 1000, layers=\"m2\"): b's m2 at (0.84, 4)-(1.83, 4.35) um is 0.35 um wide, less than 1 um",
                "width((\"b\", \"c\"), 1000, layers=\"m2\"): c has no wire on m2 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("via2", (1670, 780, 1870, 980), "vss", false),
                ("m4", (6160, 4010, 7160, 4410), "vdd", false),
                ("m1", (3310, 200, 4110, 300), "a", false),
                ("m3", (1605, 515, 1935, 1245), "vss", false),
                ("m1", (1640, 720, 1900, 1040), "vss", false),
                ("m4", (2650, 7190, 3360, 7490), "c", false),
                ("via3", (3110, 7240, 3310, 7440), "c", false),
                ("m2", (1725, 5300, 2095, 5580), "vdd", false),
                ("m3", (1745, 5065, 2075, 5815), "vdd", false),
                ("m5", (4020, 3790, 9850, 4790), "a", false),
                ("via2", (1810, 5340, 2010, 5540), "vdd", false),
                ("via3", (1810, 5340, 2010, 5540), "vdd", false),
                ("via3", (6220, 6630, 6420, 6830), "vss", false),
                ("m2", (1585, 740, 1955, 1020), "vss", false),
                ("m3", (6160, 6355, 6480, 7105), "vss", false),
                ("m4", (1545, 5275, 2275, 5605), "vdd", false),
                ("m3", (5305, 865, 5635, 1595), "b", false),
                ("via4", (5730, 3890, 6530, 4690), "a", false),
                ("via4", (4120, 3890, 4920, 4690), "a", false),
                ("via1", (1695, 805, 1845, 955), "vss", false),
                ("via2", (5370, 1130, 5570, 1330), "b", false),
                ("m5", (5520, 5480, 7120, 7980), "vss", false),
                ("via3", (2700, 7240, 2900, 7440), "c", false),
                ("m3", (5700, 5710, 5980, 7710), "", true),
                ("m2", (5285, 1090, 5655, 1370), "b", false),
                ("m4", (5730, 6140, 6910, 7320), "vss", false),
                ("via4", (7340, 3890, 8140, 4690), "a", false),
                ("via4", (8950, 3890, 9750, 4690), "a", false),
                ("via4", (5920, 6330, 6720, 7130), "vss", false),
            ],
            statements: &[
                (&["b", "vss"], 560, &[], "width((\"b\", \"vss\"), 560)"),
                (&["c", "vss"], 1000, &[], "width((\"c\", \"vss\"), 1000)"),
                (
                    &["a", "a", "b"],
                    2000,
                    &["m9"],
                    "width((\"a\", \"a\", \"b\"), 2000, layers=\"m9\")",
                ),
            ],
            answer: Ok(&[
                "width((\"a\", \"a\", \"b\"), 2000, layers=\"m9\"): a has no metal on m9 to size",
                "width((\"a\", \"a\", \"b\"), 2000, layers=\"m9\"): a has no metal on m9 to size",
                "width((\"a\", \"a\", \"b\"), 2000, layers=\"m9\"): b has no metal on m9 to size",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m2", (6550, 6280, 7010, 6740), "c", false),
                ("via4", (2080, 7410, 2340, 7670), "b", false),
                ("m5", (0, 1500, 400, 3500), "vdd", false),
                ("m1", (3590, 4290, 3870, 9290), "b", false),
                ("m4", (7880, 2010, 8680, 2210), "", false),
                ("via2", (6630, 7880, 6890, 8140), "vdd", false),
                ("via2", (8490, 7880, 8750, 8140), "vdd", false),
                ("m2", (1740, 6480, 2040, 11480), "a", false),
                ("via2", (220, 710, 480, 970), "vdd", false),
                ("via2", (7870, 7880, 8130, 8140), "vdd", false),
                ("m1", (4100, 7770, 5100, 8570), "a", false),
                ("m4", (2400, 5650, 2800, 6050), "", false),
                ("m2", (6530, 7780, 8850, 8240), "vdd", false),
                ("m1", (3550, 3910, 5550, 4210), "vdd", false),
                ("m5", (4990, 3030, 6270, 3690), "c", false),
                ("via4", (5810, 3230, 6070, 3490), "c", false),
                ("via4", (5190, 3230, 5450, 3490), "c", false),
                ("m5", (2030, 7360, 3010, 7720), "b", false),
                ("via1", (6650, 6380, 6910, 6640), "c", false),
                ("via2", (7250, 7880, 7510, 8140), "vdd", false),
                ("m3", (210, 580, 490, 1100), "vdd", false),
                ("via4", (2700, 7410, 2960, 7670), "b", false),
                ("m4", (2540, 6480, 3340, 7040), "vss", false),
                ("m2", (90, 700, 610, 980), "vdd", false),
            ],
            statements: &[
                (
                    &["b", "c"],
                    1000,
                    &["m2", "m3"],
                    "width((\"b\", \"c\"), 1000, layers=(\"m2\", \"m3\"))",
                ),
                (&["a"], 400, &["m2"], "width(\"a\", 400, layers=\"m2\")"),
            ],
            answer: Ok(&[
                "width((\"b\", \"c\"), 1000, layers=(\"m2\", \"m3\")): b has no metal on m2, m3 to size",
                "width((\"b\", \"c\"), 1000, layers=(\"m2\", \"m3\")): c has no metal on m3 to size",
                "width((\"b\", \"c\"), 1000, layers=(\"m2\", \"m3\")): c has no wire on m2, m3 to size",
                "width(\"a\", 400, layers=\"m2\"): a's m2 at (1.74, 6.48)-(2.04, 11.48) um is 0.3 um wide, less than 0.4 um",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("m1", (560, 3780, 660, 3980), "vss", false),
                ("m2", (1400, 4850, 1720, 5110), "", false),
                ("m1", (2060, 5220, 2320, 5540), "", false),
                ("m2", (2005, 5240, 2375, 5520), "", false),
                ("m5", (6640, 2470, 7440, 3030), "vdd", false),
                ("via3", (7440, 910, 7640, 1110), "b", false),
                ("via3", (5180, 7280, 5380, 7480), "a", false),
                ("m3", (7375, 635, 7705, 1385), "b", false),
                ("via2", (2090, 5280, 2290, 5480), "", false),
                ("m4", (2200, 1260, 2600, 1460), "c", true),
                ("m5", (6420, 3210, 7420, 4010), "c", false),
                ("m2", (7370, 230, 7570, 430), "vdd", false),
                ("via1", (2115, 5305, 2265, 5455), "", false),
                ("m4", (4980, 7080, 5580, 7680), "a", false),
                ("m5", (5550, 6610, 6350, 6810), "c", false),
                ("m3", (5800, 1790, 6000, 2190), "vss", true),
                ("m2", (5100, 2560, 10100, 2760), "c", false),
                ("m3", (3910, 6310, 4210, 11310), "b", false),
                ("m5", (3640, 6580, 4440, 7140), "b", false),
                ("via1", (1485, 4905, 1635, 5055), "", false),
                ("m4", (7175, 845, 7905, 1175), "b", false),
                ("m2", (4450, 4480, 5450, 6480), "vdd", false),
                ("via2", (7440, 910, 7640, 1110), "b", false),
                ("m1", (3830, 6310, 4030, 7110), "", false),
                ("m1", (1430, 4820, 1690, 5140), "", false),
                ("m3", (2025, 5015, 2355, 5745), "", false),
                ("m2", (7355, 870, 7725, 1150), "b", false),
            ],
            statements: &[
                (&["a", "b"], 1000, &[], "width((\"a\", \"b\"), 1000)"),
                (&["a"], 280, &[], "width(\"a\", 280)"),
            ],
            answer: Ok(&[
                "width((\"a\", \"b\"), 1000): b's m3 at (3.91, 6.31)-(4.21, 11.31) um is 0.3 um wide, less than 1 um",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via1", (7220, 3500, 7480, 3760), "", false),
                ("via1", (6400, 3500, 6660, 3760), "", false),
                ("m5", (3240, 6910, 3640, 7010), "b", false),
                ("m4", (2970, 1990, 3530, 2390), "b", false),
                ("m4", (4980, 3520, 5180, 4080), "vss", false),
                ("m1", (2930, 5110, 3230, 7110), "vss", false),
                ("m2", (6180, 960, 6980, 1060), "", false),
                ("m2", (5580, 2260, 6380, 2360), "", false),
                ("m4", (7520, 6320, 8320, 6620), "c", false),
                ("m1", (4170, 3800, 4470, 4600), "vss", false),
                ("via1", (5580, 3500, 5840, 3760), "", false),
                ("m1", (5380, 3300, 7680, 3960), "", false),
            ],
            statements: &[
                (&["vss"], 280, &[], "width(\"vss\", 280)"),
                (
                    &["a", "a", "b"],
                    2000,
                    &["m9"],
                    "width((\"a\", \"a\", \"b\"), 2000, layers=\"m9\")",
                ),
            ],
            answer: Ok(&[
                "width(\"vss\", 280): vss's m4 at (4.98, 3.52)-(5.18, 4.08) um is 0.2 um wide, less than 0.28 um",
                "width((\"a\", \"a\", \"b\"), 2000, layers=\"m9\"): a has no metal on m9 to size",
                "width((\"a\", \"a\", \"b\"), 2000, layers=\"m9\"): a has no metal on m9 to size",
                "width((\"a\", \"a\", \"b\"), 2000, layers=\"m9\"): b has no metal on m9 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("poly", (100, 100, 300, 400), "a", false),
                ("via4", (6630, 3500, 7430, 4300), "a", false),
                ("m3", (3360, 4560, 3460, 4760), "vss", false),
                ("via2", (2640, 660, 2840, 860), "vss", false),
                ("via1", (5060, 760, 5210, 910), "vss", false),
                ("m3", (520, 5390, 920, 7390), "", false),
                ("m5", (7650, 2370, 8050, 4370), "vdd", false),
                ("m1", (1120, 4210, 1520, 4770), "vdd", false),
                ("via3", (3680, 1580, 3880, 1780), "", false),
                ("m4", (6440, 3310, 7620, 4490), "a", false),
                ("via1", (3175, 3805, 3325, 3955), "vss", false),
                ("m3", (2100, 5445, 2420, 6195), "a", false),
                ("via2", (7940, 7360, 8140, 7560), "b", false),
                ("m1", (5980, 1990, 6240, 2310), "b", false),
                ("m3", (3085, 3515, 3415, 4245), "vss", false),
                ("m2", (7160, 3340, 7480, 3600), "a", false),
                ("m3", (3645, 4785, 3975, 5515), "vss", false),
                ("m5", (40, 3740, 1640, 6240), "b", false),
                ("via2", (6010, 2050, 6210, 2250), "b", false),
                ("m4", (4310, 7300, 5310, 8100), "a", false),
                ("via3", (250, 990, 450, 1190), "b", false),
                ("m2", (5925, 2010, 6295, 2290), "b", false),
                ("m2", (3065, 3740, 3435, 4020), "vss", false),
                ("m1", (3120, 3720, 3380, 4040), "vss", false),
                ("via3", (1070, 990, 1270, 1190), "b", false),
                ("m4", (5000, 410, 5400, 970), "vdd", false),
                ("via3", (1480, 990, 1680, 1190), "b", false),
                ("m3", (2575, 395, 2905, 1125), "vss", false),
                ("m1", (5930, 20, 6230, 820), "c", false),
                ("m1", (7190, 3310, 7450, 3630), "a", false),
                ("m4", (6210, 4880, 6610, 5280), "a", false),
                ("via2", (3150, 3780, 3350, 3980), "vss", false),
                ("via2", (3710, 5050, 3910, 5250), "vss", false),
                ("m5", (6230, 2650, 7830, 5150), "a", false),
                ("m1", (6050, 6540, 6610, 6940), "vss", true),
                ("via2", (8340, 7360, 8540, 7560), "b", false),
                ("m3", (5945, 1785, 6275, 2515), "b", false),
                ("via2", (7540, 7360, 7740, 7560), "b", false),
                ("m4", (3415, 1515, 4145, 1845), "", false),
                ("via3", (660, 990, 860, 1190), "b", false),
                ("via1", (7245, 3395, 7395, 3545), "a", false),
                ("m2", (1040, 3130, 3040, 3930), "a", false),
                ("m3", (3615, 1305, 3945, 2055), "", false),
                ("m4", (150, 890, 1780, 1290), "b", false),
                ("via3", (2160, 5720, 2360, 5920), "a", false),
                ("via4", (440, 4590, 1240, 5390), "b", false),
                ("m2", (4960, 660, 5310, 1010), "vss", false),
                ("m2", (3595, 1540, 3965, 1820), "", false),
                ("m4", (250, 4400, 1430, 5580), "b", false),
                ("via2", (3680, 1580, 3880, 1780), "", false),
                ("m2", (3625, 5010, 3995, 5290), "vss", false),
                ("m4", (1895, 5655, 2625, 5985), "a", false),
                ("m4", (6980, 1010, 11980, 1210), "vss", false),
                ("m9", (100, 100, 200, 500), "a", false),
                ("m3", (7440, 7260, 8640, 7660), "b", false),
                ("m2", (2555, 620, 2925, 900), "vss", false),
                ("via1", (6035, 2075, 6185, 2225), "b", false),
            ],
            statements: &[(&["b", "c"], 280, &[], "width((\"b\", \"c\"), 280)")],
            answer: Ok(&["width((\"b\", \"c\"), 280): c has no metal on m2, m3, m4, m5 to size"]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m1", (1350, 5840, 1750, 7840), "a", false),
                ("via4", (2580, 1810, 2840, 2070), "vdd", false),
                ("via4", (6680, 7090, 6940, 7350), "a", false),
                ("via2", (10, 7780, 270, 8040), "a", false),
                ("via3", (6680, 7090, 6940, 7350), "a", false),
                ("m3", (410, 6530, 2410, 6810), "vdd", false),
                ("m4", (2450, 1800, 2970, 2080), "vdd", false),
                ("m5", (6590, 6580, 7030, 7860), "a", false),
                ("m1", (6140, 610, 6420, 1010), "", false),
                ("m4", (6550, 7080, 7070, 7360), "a", false),
                ("m5", (2490, 1300, 2930, 2580), "vdd", false),
                ("m3", (-90, 7680, 370, 8140), "a", false),
                ("m3", (6670, 6960, 6950, 7480), "a", false),
            ],
            statements: &[(
                &["vss"],
                1000,
                &["m2", "m4"],
                "width(\"vss\", 1000, layers=(\"m2\", \"m4\"))",
            )],
            answer: Ok(&[
                "width(\"vss\", 1000, layers=(\"m2\", \"m4\")): vss has no metal on m2, m4 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("via4", (6940, 2560, 7740, 3360), "", false),
                ("via4", (5160, 4560, 5960, 5360), "b", false),
                ("m4", (285, 3285, 1015, 3615), "a", false),
                ("via3", (6460, 7040, 6660, 7240), "", false),
                ("m5", (6540, 1710, 8140, 4210), "", false),
                ("via2", (440, 6790, 640, 6990), "c", false),
                ("m4", (175, 6725, 905, 7055), "c", false),
                ("m4", (1690, 6270, 2490, 6470), "b", false),
                ("m4", (-305, 7505, 425, 7835), "", false),
                ("via3", (480, 4550, 680, 4750), "c", false),
                ("m3", (420, 4275, 740, 5025), "c", false),
                ("m5", (-220, 3400, 1380, 5900), "c", false),
                ("via4", (2340, 3580, 3140, 4380), "c", false),
                ("via3", (6870, 7040, 7070, 7240), "", false),
                ("m5", (5350, 6330, 5750, 6530), "", false),
                ("via4", (180, 4250, 980, 5050), "c", false),
                ("m3", (7110, 7690, 12110, 7790), "vss", false),
                ("m3", (490, 3075, 810, 3825), "a", false),
                ("via2", (2950, 7720, 3150, 7920), "vdd", false),
                ("m4", (6410, 6990, 7530, 7290), "", false),
                ("m4", (4350, 50, 4750, 330), "vdd", false),
                ("m4", (2150, 3390, 3330, 4570), "c", false),
                ("m3", (375, 6515, 705, 7265), "c", false),
                ("m5", (3880, 6450, 5480, 8950), "vss", false),
                ("m4", (3100, 7450, 3300, 7750), "a", false),
                ("m4", (5160, 7530, 5460, 8330), "b", false),
                ("via4", (4280, 7300, 5080, 8100), "vss", false),
                ("via2", (3350, 7720, 3550, 7920), "vdd", false),
                ("m3", (6890, 2570, 7290, 2770), "c", false),
                ("via3", (4000, 7820, 4200, 8020), "a", false),
                ("m4", (4090, 7110, 5270, 8290), "vss", false),
                ("m4", (3500, 4510, 7620, 5410), "b", false),
                ("via4", (3550, 4560, 4350, 5360), "b", false),
                ("m5", (4580, 1350, 5580, 6350), "", false),
                ("via3", (7280, 7040, 7480, 7240), "", false),
                ("m5", (6150, 5280, 6550, 6280), "b", false),
                ("m3", (-100, 7295, 220, 8045), "", false),
                ("m4", (6750, 2370, 7930, 3550), "", false),
                ("m4", (3950, 7770, 4650, 8070), "a", false),
                ("m1", (4760, 5000, 5160, 5100), "b", false),
                ("via3", (3250, 390, 3450, 590), "vdd", false),
                ("m2", (5700, 7720, 5900, 8720), "", true),
                ("via3", (3360, 1490, 3560, 1690), "vdd", false),
                ("m4", (4300, 3670, 5300, 4470), "vdd", false),
                ("via3", (3660, 390, 3860, 590), "vdd", false),
                ("m4", (-10, 4060, 1170, 5240), "c", false),
                ("m4", (3200, 340, 4320, 640), "vdd", false),
                ("m3", (2800, 2540, 3100, 2840), "vss", false),
                ("via3", (4400, 7820, 4600, 8020), "a", false),
                ("via3", (3760, 1490, 3960, 1690), "vdd", false),
                ("via3", (4160, 1490, 4360, 1690), "vdd", false),
                ("m2", (5430, 2730, 10430, 2930), "vdd", false),
                ("via3", (2850, 2590, 3050, 2790), "vss", false),
                ("m3", (2750, 7520, 3750, 8120), "vdd", false),
                ("m2", (4820, 6760, 6820, 6960), "a", false),
                ("via3", (440, 6790, 640, 6990), "c", false),
                ("m5", (1940, 2730, 3540, 5230), "c", false),
                ("m4", (4280, 1350, 4840, 2150), "vss", false),
                ("m4", (2860, 1390, 4460, 1790), "vdd", false),
                ("via3", (4070, 390, 4270, 590), "vdd", false),
                ("via4", (6770, 4560, 7570, 5360), "b", false),
                ("via3", (550, 3350, 750, 3550), "a", false),
                ("m2", (355, 6750, 725, 7030), "c", false),
                ("via3", (2960, 1490, 3160, 1690), "vdd", false),
                ("via3", (-40, 7570, 160, 7770), "", false),
            ],
            statements: &[
                (
                    &["a", "c"],
                    280,
                    &["m5"],
                    "width((\"a\", \"c\"), 280, layers=\"m5\")",
                ),
                (
                    &["a", "a", "b"],
                    400,
                    &["m3", "m2"],
                    "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\"))",
                ),
            ],
            answer: Ok(&[
                "width((\"a\", \"c\"), 280, layers=\"m5\"): a has no metal on m5 to size",
                "width((\"a\", \"c\"), 280, layers=\"m5\"): c has no wire on m5 to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): a's m2 at (4.82, 6.76)-(6.82, 6.96) um is 0.2 um wide, less than 0.4 um",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): a's m2 at (4.82, 6.76)-(6.82, 6.96) um is 0.2 um wide, less than 0.4 um",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): b has no metal on m3, m2 to size",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m1", (4760, 3910, 4960, 4470), "vss", false),
                ("m5", (2750, 3260, 3190, 4540), "b", false),
                ("m2", (370, 5450, 890, 5730), "vss", false),
                ("m1", (3230, 4730, 8230, 5530), "vdd", false),
                ("via4", (4220, 1260, 4480, 1520), "b", false),
                ("m1", (500, 5310, 760, 5870), "vss", false),
                ("m4", (4170, 1210, 4530, 1570), "b", false),
                ("m1", (6860, 2360, 7140, 7360), "a", false),
                ("m2", (7030, 2030, 7550, 2310), "a", false),
                ("m5", (3920, 3990, 4380, 4450), "a", false),
                ("m4", (850, 600, 1250, 1160), "b", false),
                ("m4", (2710, 3760, 3230, 4040), "b", false),
                ("m2", (3820, 7950, 3920, 12950), "b", false),
                ("via4", (2840, 3770, 3100, 4030), "b", false),
                ("via1", (7160, 2040, 7420, 2300), "a", false),
                ("m1", (7160, 1890, 7420, 2450), "a", false),
                ("via4", (4020, 4090, 4280, 4350), "a", false),
                ("m1", (7900, 740, 8100, 1040), "vss", false),
                ("via1", (500, 5460, 760, 5720), "vss", false),
            ],
            statements: &[
                (&["a", "b"], 280, &[], "width((\"a\", \"b\"), 280)"),
                (
                    &["a", "a", "b"],
                    400,
                    &["m3", "m2"],
                    "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\"))",
                ),
            ],
            answer: Ok(&[
                "width((\"a\", \"b\"), 280): b's m2 at (3.82, 7.95)-(3.92, 12.95) um is 0.1 um wide, less than 0.28 um",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): a has no metal on m3 to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): a has no wire on m3, m2 to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): a has no metal on m3 to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): a has no wire on m3, m2 to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): b has no metal on m3 to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=(\"m3\", \"m2\")): b's m2 at (3.82, 7.95)-(3.92, 12.95) um is 0.1 um wide, less than 0.4 um",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("via3", (-70, 1860, 130, 2060), "a", false),
                ("m1", (5390, 1860, 6190, 2260), "vss", false),
                ("via3", (4560, 4800, 4760, 5000), "c", false),
                ("m2", (2160, 7790, 3160, 8390), "", false),
                ("m4", (1170, 6010, 1470, 6210), "vss", false),
                ("m5", (-770, 710, 830, 3210), "a", false),
                ("via2", (7650, 3210, 7850, 3410), "b", false),
                ("m2", (4350, 7570, 9350, 7770), "", false),
                ("m3", (7810, 5030, 8210, 5590), "", false),
                ("m2", (7640, 1000, 8040, 1300), "b", false),
                ("m3", (1240, 1150, 2040, 1350), "c", false),
                ("via3", (5160, 4800, 5360, 5000), "c", false),
                ("m4", (4460, 4700, 5460, 5100), "c", false),
                ("m1", (6760, 2210, 7040, 2610), "", false),
                ("m4", (4060, 400, 4340, 800), "vss", false),
                ("via2", (2360, 7990, 2560, 8190), "", false),
                ("m4", (-560, 1370, 620, 2550), "a", false),
                ("m2", (210, 6790, 310, 7590), "vdd", false),
                ("m2", (7450, 3010, 8460, 3610), "b", false),
                ("m4", (520, 3190, 620, 3390), "c", false),
                ("via4", (-370, 1560, 430, 2360), "a", false),
                ("via2", (2760, 7990, 2960, 8190), "", false),
                ("m3", (7700, 3150, 8100, 3250), "", false),
                ("m3", (-130, 1585, 190, 2335), "a", false),
                ("via2", (8060, 3210, 8260, 3410), "b", false),
            ],
            statements: &[(
                &["b", "c"],
                280,
                &["m2", "m4"],
                "width((\"b\", \"c\"), 280, layers=(\"m2\", \"m4\"))",
            )],
            answer: Ok(&[
                "width((\"b\", \"c\"), 280, layers=(\"m2\", \"m4\")): b has no metal on m4 to size",
                "width((\"b\", \"c\"), 280, layers=(\"m2\", \"m4\")): c has no metal on m2 to size",
                "width((\"b\", \"c\"), 280, layers=(\"m2\", \"m4\")): c has no wire on m2, m4 to size",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m2", (4350, 6700, 7470, 7360), "a", false),
                ("via1", (3070, 220, 3330, 480), "b", false),
                ("m3", (7370, 170, 7650, 690), "", false),
                ("via2", (7380, 300, 7640, 560), "", false),
                ("via3", (6660, 5280, 6920, 5540), "c", false),
                ("via1", (2260, 1830, 2520, 2090), "a", false),
                ("m1", (2260, 1680, 2520, 2240), "a", false),
                ("via1", (6190, 6900, 6450, 7160), "a", false),
                ("via2", (4430, 2690, 4690, 2950), "", false),
                ("m2", (5840, 4440, 6360, 4720), "b", false),
                ("via1", (5370, 6900, 5630, 7160), "a", false),
                ("m3", (6650, 5150, 6930, 5670), "c", false),
                ("via3", (2260, 410, 2520, 670), "c", false),
                ("via2", (2420, 780, 2680, 1040), "vdd", false),
                ("via1", (5970, 4450, 6230, 4710), "b", false),
                ("m1", (5490, 210, 7490, 1210), "b", false),
                ("via1", (2450, 220, 2710, 480), "b", false),
                ("m3", (4150, 5820, 6150, 6220), "b", false),
                ("m3", (2410, 650, 2690, 1170), "vdd", false),
                ("m1", (2400, 170, 3380, 530), "b", false),
                ("m1", (5970, 4300, 6230, 4860), "b", false),
                ("m2", (4300, 2680, 4820, 2960), "", false),
                ("via3", (7380, 300, 7640, 560), "", false),
                ("m4", (7250, 290, 7770, 570), "", false),
                ("via1", (7010, 6900, 7270, 7160), "a", false),
                ("m3", (3360, 4200, 4160, 5000), "vdd", false),
                ("via2", (2260, 1830, 2520, 2090), "a", false),
                ("m3", (2250, 280, 2530, 800), "c", false),
                ("via3", (4430, 2690, 4690, 2950), "", false),
                ("m2", (2130, 1820, 2650, 2100), "a", false),
                ("m1", (5440, 6920, 5640, 8920), "vdd", false),
                ("via2", (5970, 4450, 6230, 4710), "b", false),
                ("m2", (230, 7790, 630, 7890), "vss", false),
                ("m3", (5960, 4320, 6240, 4840), "b", false),
                ("m3", (4420, 2560, 4700, 3080), "", false),
                ("m4", (3060, 3480, 3860, 3680), "", false),
                ("m4", (6530, 5270, 7050, 5550), "c", false),
                ("m2", (7250, 290, 7770, 570), "", false),
                ("m2", (6530, 5270, 7050, 5550), "c", false),
                ("m3", (2250, 1700, 2530, 2220), "a", false),
                ("m4", (2130, 400, 2650, 680), "c", false),
                ("m2", (2290, 770, 2810, 1050), "vdd", false),
                ("m4", (4300, 2680, 4820, 2960), "", false),
                ("via1", (4550, 6900, 4810, 7160), "a", false),
                ("via2", (6660, 5280, 6920, 5540), "c", false),
            ],
            statements: &[
                (&["a", "vss"], 1000, &[], "width((\"a\", \"vss\"), 1000)"),
                (
                    &["c", "vss"],
                    560,
                    &["m5"],
                    "width((\"c\", \"vss\"), 560, layers=\"m5\")",
                ),
            ],
            answer: Ok(&[
                "width((\"a\", \"vss\"), 1000): a's m2 at (4.35, 6.7)-(7.47, 7.36) um is 0.66 um wide, less than 1 um",
                "width((\"c\", \"vss\"), 560, layers=\"m5\"): c has no metal on m5 to size",
                "width((\"c\", \"vss\"), 560, layers=\"m5\"): vss has no metal on m5 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("via2", (5410, 580, 5610, 780), "b", false),
                ("m5", (3480, 150, 3880, 2150), "vss", false),
                ("via2", (5010, 580, 5210, 780), "b", false),
                ("m4", (6830, 4900, 6930, 5700), "c", false),
                ("m2", (7970, 1620, 8770, 1900), "vdd", false),
                ("m3", (4110, 3210, 4390, 3410), "vss", false),
                ("m4", (1970, 5720, 3150, 6900), "b", false),
                ("m5", (6450, 3840, 8050, 6340), "vss", false),
                ("m4", (3860, 1220, 5040, 2400), "b", false),
                ("m2", (2540, 7530, 2840, 8330), "", false),
                ("m4", (6660, 4500, 7840, 5680), "vss", false),
                ("via2", (6210, 580, 6410, 780), "b", false),
                ("via4", (2160, 5910, 2960, 6710), "b", false),
                ("via3", (7150, 4990, 7350, 5190), "vss", false),
                ("via3", (4350, 1710, 4550, 1910), "b", false),
                ("m3", (2530, 3690, 2810, 5690), "b", false),
                ("m4", (4420, 2540, 5420, 3540), "vss", false),
                ("m3", (7090, 4715, 7410, 5465), "vss", false),
                ("m5", (1760, 5060, 3360, 7560), "b", false),
                ("m2", (1740, 1980, 2740, 6980), "vdd", false),
                ("m1", (2940, 7110, 3340, 12110), "c", false),
                ("m4", (200, 6470, 400, 6750), "b", false),
                ("m2", (820, 330, 920, 5330), "a", false),
                ("m2", (4810, 380, 6610, 980), "b", false),
                ("m3", (2320, 4370, 2520, 4930), "", false),
                ("m1", (1780, 3390, 1980, 3790), "", false),
                ("via4", (6850, 4690, 7650, 5490), "vss", false),
                ("via4", (4520, 2640, 5320, 3440), "vss", false),
                ("m3", (4290, 1435, 4610, 2185), "b", false),
                ("via2", (5810, 580, 6010, 780), "b", false),
                ("m4", (4900, 7680, 5180, 8480), "b", false),
                ("m4", (6990, 6810, 11990, 7010), "", false),
                ("via4", (4050, 1410, 4850, 2210), "b", false),
                ("m5", (3650, 560, 5250, 3060), "b", false),
            ],
            statements: &[(&["b"], 560, &[], "width(\"b\", 560)")],
            answer: Ok(&[
                "width(\"b\", 560): b's m3 at (2.53, 3.69)-(2.81, 5.69) um is 0.28 um wide, less than 0.56 um",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via1", (6860, 3870, 7120, 4130), "", false),
                ("m1", (5900, 5170, 6700, 5970), "c", false),
                ("m2", (5420, 5150, 6700, 5810), "", false),
                ("via4", (4090, 3310, 4350, 3570), "", false),
                ("m5", (7250, 2430, 12250, 3230), "b", false),
                ("m3", (6850, 3740, 7130, 4260), "", false),
                ("via1", (6240, 5350, 6500, 5610), "", false),
                ("m2", (1500, 2170, 3500, 2370), "vss", false),
                ("m4", (2000, 3110, 4550, 3770), "", false),
                ("via2", (2190, 6460, 2450, 6720), "", false),
                ("via3", (7820, 4100, 8080, 4360), "", false),
                ("m2", (6730, 3860, 7250, 4140), "", false),
                ("m3", (7810, 3970, 8090, 4490), "", false),
                ("m3", (4200, 420, 4500, 620), "vdd", false),
                ("m4", (4060, 3660, 4340, 4060), "b", false),
                ("m2", (1370, 6260, 3270, 6920), "", false),
                ("m1", (6860, 3720, 7120, 4280), "", false),
                ("via4", (3460, 3310, 3720, 3570), "", false),
                ("m4", (1530, 5300, 6530, 6300), "a", false),
                ("via1", (2480, 870, 2740, 1130), "vss", false),
                ("m2", (2070, 6560, 2170, 6960), "", false),
                ("via2", (1570, 6460, 1830, 6720), "", false),
                (
                    "m2",
                    (9223372036854770807, 0, 9223372036854775807, 260),
                    "a",
                    false,
                ),
                ("via2", (6860, 3870, 7120, 4130), "", false),
                ("m2", (290, 7500, 490, 8060), "c", false),
                ("via1", (5620, 5350, 5880, 5610), "", false),
                ("m5", (7530, 870, 12530, 1070), "a", false),
                ("via4", (2200, 3310, 2460, 3570), "", false),
                ("via4", (2830, 3310, 3090, 3570), "", false),
                ("m4", (7690, 4090, 8210, 4370), "", false),
                ("m2", (5460, 7920, 5560, 8720), "a", false),
                ("m2", (2430, 820, 2790, 1180), "vss", false),
                ("m3", (680, 4450, 1080, 4750), "", false),
                ("via2", (2810, 6460, 3070, 6720), "", false),
                (
                    "via1",
                    (9223372036854775547, 0, 9223372036854775807, 260),
                    "a",
                    false,
                ),
                ("m1", (2690, 4700, 3250, 6700), "vss", false),
            ],
            statements: &[(
                &["b", "vss"],
                400,
                &["m2"],
                "width((\"b\", \"vss\"), 400, layers=\"m2\")",
            )],
            answer: Ok(&[
                "width((\"b\", \"vss\"), 400, layers=\"m2\"): b has no metal on m2 to size",
                "width((\"b\", \"vss\"), 400, layers=\"m2\"): vss's m2 at (1.5, 2.17)-(3.5, 2.37) um is 0.2 um wide, less than 0.4 um",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("via3", (3320, 7660, 3520, 7860), "c", false),
                ("m4", (3495, 3075, 4225, 3405), "a", false),
                ("m1", (3680, 3490, 5680, 4490), "a", false),
                ("m1", (2500, 70, 3690, 620), "a", false),
                ("m2", (7050, 1920, 9050, 2720), "c", false),
                ("via3", (6270, 2470, 6470, 2670), "c", false),
                ("via1", (2700, 270, 2850, 420), "a", false),
                ("via2", (1420, 710, 1620, 910), "", false),
                ("m5", (4240, 2040, 4640, 2340), "", false),
                ("m4", (3055, 7595, 3785, 7925), "c", false),
                ("via1", (3020, 270, 3170, 420), "a", false),
                ("m4", (6005, 2405, 6735, 2735), "c", false),
                ("m3", (2340, 130, 2540, 230), "c", false),
                ("m5", (710, -280, 2310, 2220), "vdd", false),
                ("via1", (1445, 735, 1595, 885), "", false),
                ("m4", (2520, 5840, 2720, 6640), "c", false),
                ("m4", (5730, 7400, 6910, 8580), "b", false),
                ("via4", (5920, 7590, 6720, 8390), "b", false),
                ("via3", (1410, 870, 1610, 1070), "vdd", false),
                ("m2", (3675, 3100, 4045, 3380), "a", false),
                ("m4", (7910, 6590, 9910, 7150), "a", false),
                ("via1", (3340, 270, 3490, 420), "a", false),
                ("m3", (3695, 2865, 4025, 3615), "a", false),
                ("via3", (3760, 3140, 3960, 3340), "a", false),
                ("m3", (6210, 2195, 6530, 2945), "c", false),
                ("m5", (5520, 6740, 7120, 9240), "b", false),
                ("via2", (3760, 3140, 3960, 3340), "a", false),
                ("m3", (3260, 7385, 3580, 8135), "c", false),
                ("m3", (5280, 455, 5600, 1205), "", false),
                ("m4", (920, 380, 2100, 1560), "vdd", false),
                ("m2", (1335, 670, 1705, 950), "", false),
                ("via4", (1110, 570, 1910, 1370), "vdd", false),
                ("m3", (1350, 595, 1670, 1345), "vdd", false),
                ("m2", (2330, 1910, 2890, 3910), "b", false),
                ("via3", (5340, 730, 5540, 930), "", false),
                ("m2", (1290, 4340, 1590, 5140), "vss", false),
                ("m1", (1390, 650, 1650, 970), "", false),
                ("m3", (1355, 445, 1685, 1175), "", false),
                ("m4", (5075, 665, 5805, 995), "", false),
            ],
            statements: &[
                (&["vss"], 280, &["m5"], "width(\"vss\", 280, layers=\"m5\")"),
                (&["vss"], 1000, &[], "width(\"vss\", 1000)"),
            ],
            answer: Ok(&[
                "width(\"vss\", 280, layers=\"m5\"): vss has no metal on m5 to size",
                "width(\"vss\", 1000): vss's m2 at (1.29, 4.34)-(1.59, 5.14) um is 0.3 um wide, less than 1 um",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via3", (6460, 4950, 6720, 5210), "b", false),
                ("m3", (5690, 910, 6090, 1110), "a", false),
                ("m2", (6330, 4940, 6850, 5220), "b", false),
                ("via4", (1070, 4700, 1330, 4960), "c", false),
                ("via4", (1890, 4700, 2150, 4960), "c", false),
                ("m3", (6450, 4820, 6730, 5340), "b", false),
                ("m2", (290, 5970, 810, 6250), "a", false),
                ("m1", (6320, 2430, 6720, 2830), "c", false),
                ("m5", (5070, 4140, 5470, 9140), "b", false),
                ("m2", (1310, 7780, 2110, 8340), "c", false),
                ("m4", (6330, 4940, 6850, 5220), "b", false),
                ("m5", (7150, 350, 12150, 550), "", false),
                ("m4", (360, 6120, 880, 6400), "vdd", false),
                ("m3", (3050, 7790, 3350, 12790), "vdd", false),
                ("via2", (3450, 5180, 3710, 5440), "a", false),
                ("m4", (4490, 6700, 5010, 6980), "c", false),
                ("m4", (3910, 4110, 4430, 4390), "vdd", false),
                ("m5", (300, 310, 960, 970), "vdd", false),
                ("m4", (840, 6360, 1400, 6760), "c", false),
                ("via3", (4040, 4120, 4300, 4380), "vdd", false),
                ("m2", (1870, 1200, 2670, 3200), "", false),
                ("m3", (4610, 6580, 4890, 7100), "c", false),
                ("m1", (1990, 6610, 6990, 6710), "a", true),
                ("m1", (100, 4710, 380, 5510), "vss", false),
                ("m5", (6540, 1880, 8540, 2180), "b", false),
                ("m4", (220, -20, 580, 340), "vss", false),
                ("via2", (490, 6130, 750, 6390), "vdd", false),
                ("m3", (3280, 1710, 4280, 2110), "a", true),
                ("m2", (7740, 4370, 8140, 9370), "a", false),
                ("via4", (500, 510, 760, 770), "vdd", false),
                ("m3", (480, 6000, 760, 6520), "vdd", false),
                ("via2", (4040, 4120, 4300, 4380), "vdd", false),
                ("via2", (6460, 4950, 6720, 5210), "b", false),
                ("m2", (360, 6120, 880, 6400), "vdd", false),
                ("m3", (4030, 3990, 4310, 4510), "vdd", false),
                ("m5", (1020, 4650, 2200, 5010), "c", false),
                ("via3", (4620, 6710, 4880, 6970), "c", false),
                ("m3", (410, 5850, 690, 6370), "a", false),
                ("m1", (7070, 1610, 7350, 1810), "b", false),
                ("via3", (490, 6130, 750, 6390), "vdd", false),
                ("m2", (3910, 4110, 4430, 4390), "vdd", false),
                ("m1", (-90, 5440, 370, 5900), "a", false),
                ("via1", (10, 5540, 270, 5800), "a", false),
                ("m2", (3350, 5080, 3810, 5540), "a", false),
                ("via2", (420, 5980, 680, 6240), "a", false),
                ("m5", (6880, 6150, 7080, 6350), "a", false),
                ("m4", (1000, 2420, 1560, 7420), "c", false),
                ("via4", (270, 30, 530, 290), "vss", false),
                ("m5", (5640, 1810, 5940, 2610), "", true),
            ],
            statements: &[(
                &["a", "vss"],
                400,
                &["m3"],
                "width((\"a\", \"vss\"), 400, layers=\"m3\")",
            )],
            answer: Ok(&[
                "width((\"a\", \"vss\"), 400, layers=\"m3\"): a has no wire on m3 to size",
                "width((\"a\", \"vss\"), 400, layers=\"m3\"): vss has no metal on m3 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("m5", (2270, 4500, 2670, 4600), "b", false),
                ("m1", (6170, 5900, 6430, 6220), "", false),
                ("m3", (3695, 7425, 4025, 8155), "", false),
                ("m5", (6200, 830, 7800, 3330), "c", false),
                ("m4", (5725, 4235, 6455, 4565), "b", false),
                ("m2", (3820, 260, 4020, 660), "vdd", false),
                ("m2", (6590, 6190, 6990, 6590), "vss", false),
                ("m2", (6115, 5920, 6485, 6200), "", false),
                ("m2", (180, 4510, 480, 4810), "b", false),
                ("m1", (4410, 3260, 5210, 4060), "", false),
                ("m1", (3730, 7630, 3990, 7950), "", false),
                ("m5", (2790, 230, 3790, 5230), "a", false),
                ("m5", (6620, 6250, 6900, 6450), "a", false),
                ("m1", (6870, 7590, 7430, 7990), "a", false),
                ("m5", (6800, 4430, 11800, 4730), "c", false),
                ("via3", (5990, 4300, 6190, 4500), "b", false),
                ("m3", (5930, 4025, 6250, 4775), "b", false),
                ("m2", (1370, 4680, 1770, 4780), "a", false),
                ("via2", (6200, 5960, 6400, 6160), "", false),
                ("m2", (3675, 7650, 4045, 7930), "", false),
                ("m2", (4280, 4350, 4830, 4900), "c", false),
                ("via4", (6600, 1680, 7400, 2480), "c", false),
                ("via1", (6225, 5985, 6375, 6135), "", false),
                ("m2", (3365, 6680, 3735, 6960), "vdd", false),
                ("via2", (230, 4560, 430, 4760), "b", false),
                ("via1", (3785, 7715, 3935, 7865), "", false),
                ("via2", (3450, 6720, 3650, 6920), "vdd", false),
                ("via2", (6690, 6290, 6890, 6490), "vss", false),
                ("m4", (6410, 1490, 7590, 2670), "c", false),
                ("m3", (3385, 6455, 3715, 7185), "vdd", false),
                ("m3", (4460, 4360, 4560, 4560), "vss", false),
                ("via1", (4480, 4550, 4630, 4700), "c", false),
                ("m3", (6135, 5695, 6465, 6425), "", false),
                ("via2", (3760, 7690, 3960, 7890), "", false),
                ("m5", (6270, 4090, 6670, 4390), "c", false),
            ],
            statements: &[
                (&["a"], 560, &[], "width(\"a\", 560)"),
                (&["vss"], 1000, &[], "width(\"vss\", 1000)"),
                (
                    &["a", "a", "b"],
                    400,
                    &["poly"],
                    "width((\"a\", \"a\", \"b\"), 400, layers=\"poly\")",
                ),
            ],
            answer: Ok(&[
                "width(\"a\", 560): a's m2 at (1.37, 4.68)-(1.77, 4.78) um is 0.1 um wide, less than 0.56 um",
                "width(\"vss\", 1000): vss's m2 at (6.59, 6.19)-(6.99, 6.59) um is 0.4 um wide, less than 1 um",
                "width((\"a\", \"a\", \"b\"), 400, layers=\"poly\"): a has no metal on poly to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=\"poly\"): a has no metal on poly to size",
                "width((\"a\", \"a\", \"b\"), 400, layers=\"poly\"): b has no metal on poly to size",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m2", (6390, 6170, 6910, 6450), "vdd", false),
                ("m1", (6140, 6510, 6240, 11510), "c", false),
                ("via3", (2570, -20, 2830, 240), "a", false),
                ("via2", (4510, 170, 4770, 430), "a", false),
                ("m4", (360, 130, 3180, 490), "vss", false),
                ("m4", (2440, -30, 2960, 250), "a", false),
                ("via1", (6520, 6180, 6780, 6440), "vdd", false),
                ("m2", (3880, 6410, 4880, 6610), "c", false),
                ("m2", (4380, 160, 4900, 440), "a", false),
                ("via3", (2190, 4670, 2450, 4930), "vdd", false),
                ("via3", (3940, 2760, 4200, 3020), "a", false),
                ("m3", (2680, 3320, 2960, 3840), "vdd", false),
                ("m5", (2100, 4160, 2540, 5440), "vdd", false),
                ("m2", (6600, 5910, 7680, 6370), "c", false),
                ("m5", (1270, 7060, 1710, 8340), "", false),
                ("m3", (0, 6770, 800, 6870), "c", false),
                ("via3", (410, 180, 670, 440), "vss", false),
                ("via2", (2050, 5870, 2310, 6130), "b", false),
                ("m2", (910, -100, 2630, 360), "vdd", false),
                ("m3", (2560, -150, 2840, 370), "a", false),
                ("m3", (2180, 4540, 2460, 5060), "vdd", false),
                ("via1", (2270, 0, 2530, 260), "vdd", false),
                ("via2", (7180, 1940, 7440, 2200), "vdd", false),
                ("via1", (2210, 7610, 2470, 7870), "b", false),
                ("via2", (2690, 3450, 2950, 3710), "vdd", false),
                ("m4", (3260, 2710, 5510, 3070), "a", false),
                ("m4", (2940, 1010, 3460, 1290), "c", false),
                ("m2", (2940, 1010, 3460, 1290), "c", false),
                ("via3", (3070, 1020, 3330, 1280), "c", false),
                ("m3", (4500, 40, 4780, 560), "a", false),
                ("m2", (2440, -30, 2960, 250), "a", false),
                ("via2", (6700, 6010, 6960, 6270), "c", false),
                ("m2", (1920, 5860, 2440, 6140), "b", false),
                ("via3", (3310, 2760, 3570, 3020), "a", false),
                ("via3", (2870, 180, 3130, 440), "vss", false),
                ("m2", (1400, 4950, 1680, 5750), "c", false),
                ("via2", (7320, 6010, 7580, 6270), "c", false),
                ("via3", (4570, 2760, 4830, 3020), "a", false),
                ("m4", (1230, 7560, 1750, 7840), "", false),
                ("via3", (5200, 2760, 5460, 3020), "a", false),
                ("m4", (2060, 4660, 2580, 4940), "vdd", false),
                ("m1", (1310, 1630, 1610, 2430), "", false),
                ("m2", (7050, 1930, 7570, 2210), "vdd", false),
                ("m4", (2560, 3440, 3080, 3720), "vdd", false),
                ("m1", (2160, 7560, 2520, 7920), "b", false),
                ("m2", (7490, 1640, 8290, 1940), "b", true),
                ("via1", (1640, 0, 1900, 260), "vdd", false),
                ("via4", (2190, 4670, 2450, 4930), "vdd", false),
                ("m3", (4880, 7120, 5680, 7680), "vdd", false),
                ("m3", (2040, 5740, 2320, 6260), "b", false),
                ("via4", (1360, 7570, 1620, 7830), "", false),
                ("m3", (3060, 890, 3340, 1410), "c", false),
                ("m1", (6520, 6030, 6780, 6590), "vdd", false),
                ("m2", (7420, 1920, 7620, 2320), "vss", false),
                ("m4", (6140, 1100, 7140, 1900), "a", false),
                ("via3", (1230, 180, 1490, 440), "vss", false),
                ("m2", (3930, 2830, 4730, 3230), "b", false),
                ("m1", (5280, 960, 5680, 5960), "b", false),
                ("via3", (2690, 3450, 2950, 3710), "vdd", false),
                ("m1", (3970, 170, 4070, 970), "", false),
                ("m3", (7170, 1810, 7450, 2330), "vdd", false),
                ("m2", (2560, 3440, 3080, 3720), "vdd", false),
                ("via2", (3070, 1020, 3330, 1280), "c", false),
                ("via3", (2050, 180, 2310, 440), "vss", false),
                ("via2", (2570, -20, 2830, 240), "a", false),
                ("via1", (1010, 0, 1270, 260), "vdd", false),
                ("m3", (2740, 1150, 3740, 1950), "b", false),
            ],
            statements: &[
                (
                    &["a", "vss"],
                    280,
                    &["m2", "m4"],
                    "width((\"a\", \"vss\"), 280, layers=(\"m2\", \"m4\"))",
                ),
                (&["a", "c"], 1000, &[], "width((\"a\", \"c\"), 1000)"),
            ],
            answer: Ok(&[
                "width((\"a\", \"c\"), 1000): a's m4 at (3.26, 2.71)-(5.51, 3.07) um is 0.36 um wide, less than 1 um (1 more wire on m4)",
                "width((\"a\", \"c\"), 1000): c's m2 at (3.88, 6.41)-(4.88, 6.61) um is 0.2 um wide, less than 1 um (2 more wires on m2)",
                "width((\"a\", \"c\"), 1000): c's m3 at (0, 6.77)-(0.8, 6.87) um is 0.1 um wide, less than 1 um",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("m1", (6990, 580, 7550, 980), "vdd", false),
                ("m5", (6350, 2580, 6750, 2780), "", false),
            ],
            statements: &[(
                &["c", "vss"],
                1000,
                &["m9"],
                "width((\"c\", \"vss\"), 1000, layers=\"m9\")",
            )],
            answer: Ok(&[
                "width((\"c\", \"vss\"), 1000, layers=\"m9\"): c has no metal on m9 to size",
                "width((\"c\", \"vss\"), 1000, layers=\"m9\"): vss has no metal on m9 to size",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via1", (7470, 1910, 7730, 2170), "vss", false),
                ("m3", (4790, 3660, 5590, 4460), "vdd", false),
                ("m1", (6520, 2870, 6920, 3170), "b", false),
                ("via3", (6180, 4620, 6440, 4880), "a", false),
                ("via2", (6370, 6760, 6630, 7020), "", false),
                ("m2", (4830, 7430, 4930, 9430), "c", false),
                ("m2", (2570, 6200, 3090, 6480), "c", false),
                ("m2", (2960, 5080, 3480, 5360), "a", false),
                ("via1", (3090, 5090, 3350, 5350), "a", false),
                ("via2", (5740, 6760, 6000, 7020), "", false),
                ("m1", (3090, 4940, 3350, 5500), "a", false),
                ("via2", (7630, 6760, 7890, 7020), "", false),
                ("m3", (2690, 6080, 2970, 6600), "c", false),
                ("via2", (2700, 6210, 2960, 6470), "c", false),
                ("m4", (5150, 1700, 5550, 1900), "c", true),
                ("m5", (5520, 6580, 5820, 11580), "a", false),
                ("m3", (1020, 1390, 1320, 6390), "vdd", false),
                ("m5", (210, 6950, 610, 7230), "b", false),
                ("via2", (7000, 6760, 7260, 7020), "", false),
                ("via3", (6990, 1970, 7250, 2230), "vss", false),
                ("m1", (7470, 1760, 7730, 2320), "vss", false),
                ("m4", (6050, 4610, 6570, 4890), "a", false),
                ("m4", (6940, 1920, 7300, 2280), "vss", false),
                ("m2", (7340, 1900, 7860, 2180), "vss", false),
                ("m5", (1920, 1060, 2200, 1260), "", false),
                ("m5", (7350, 7230, 7550, 7630), "b", false),
                ("via2", (3090, 5090, 3350, 5350), "a", false),
                ("m3", (3080, 4960, 3360, 5480), "a", false),
                ("m3", (6170, 4490, 6450, 5010), "a", false),
                ("m4", (1560, 7050, 1760, 7330), "vss", false),
                ("m3", (5640, 6660, 7990, 7120), "", false),
            ],
            statements: &[
                (
                    &["b", "vss"],
                    560,
                    &["m3", "m5"],
                    "width((\"b\", \"vss\"), 560, layers=(\"m3\", \"m5\"))",
                ),
                (
                    &["b"],
                    280,
                    &["m2", "m5"],
                    "width(\"b\", 280, layers=(\"m2\", \"m5\"))",
                ),
            ],
            answer: Ok(&[
                "width((\"b\", \"vss\"), 560, layers=(\"m3\", \"m5\")): b has no metal on m3 to size",
                "width((\"b\", \"vss\"), 560, layers=(\"m3\", \"m5\")): b has no wire on m3, m5 to size",
                "width((\"b\", \"vss\"), 560, layers=(\"m3\", \"m5\")): vss has no metal on m3, m5 to size",
                "width(\"b\", 280, layers=(\"m2\", \"m5\")): b has no metal on m2 to size",
                "width(\"b\", 280, layers=(\"m2\", \"m5\")): b has no wire on m2, m5 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("m2", (3370, 5720, 3770, 6520), "a", false),
                ("m5", (1670, 7200, 3670, 8000), "a", false),
            ],
            statements: &[
                (&["c"], 1000, &[], "width(\"c\", 1000)"),
                (&["vss"], 400, &["m4"], "width(\"vss\", 400, layers=\"m4\")"),
            ],
            answer: Ok(&[
                "width(\"c\", 1000): c has no metal on m2, m3, m4, m5 to size",
                "width(\"vss\", 400, layers=\"m4\"): vss has no metal on m4 to size",
            ]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("m3", (6005, 6835, 6335, 7585), "a", false),
                ("m2", (7155, 5930, 7525, 6210), "a", false),
                ("m4", (6595, 1795, 7325, 2125), "c", false),
                ("m4", (2570, 0, 2870, 2000), "c", false),
                ("m1", (7110, 4390, 9020, 4740), "vss", false),
                ("m5", (4350, 6550, 5150, 6950), "a", false),
                ("m5", (6650, 4780, 8650, 5060), "c", false),
                ("m2", (2260, 2650, 2660, 3050), "b", false),
                ("via3", (9120, 7020, 9320, 7220), "a", false),
                ("via1", (7210, 4490, 7360, 4640), "vss", false),
                ("m3", (7840, 6970, 9370, 7270), "a", false),
                ("via3", (6860, 1860, 7060, 2060), "c", false),
                ("m1", (4990, 50, 5790, 350), "", false),
                ("via3", (6070, 7110, 6270, 7310), "a", false),
                ("via1", (8250, 4490, 8400, 4640), "vss", false),
                ("m3", (6800, 1585, 7120, 2335), "c", false),
                ("via3", (7890, 7020, 8090, 7220), "a", false),
                ("via3", (8710, 7020, 8910, 7220), "a", false),
                ("via3", (8300, 7020, 8500, 7220), "a", false),
                ("m2", (5985, 7070, 6355, 7350), "a", false),
                ("m3", (7175, 5695, 7505, 6445), "a", false),
                ("via3", (7240, 5970, 7440, 6170), "a", false),
                ("m3", (4390, 7920, 5390, 8720), "c", false),
                ("m4", (6975, 5905, 7705, 6235), "a", false),
                ("m4", (5805, 7045, 6535, 7375), "a", false),
                ("via1", (7725, 3705, 7875, 3855), "a", false),
                ("m5", (7670, 6240, 9670, 6340), "", false),
                ("via2", (7240, 5970, 7440, 6170), "a", false),
                ("m1", (750, 3820, 1150, 4020), "vdd", false),
                ("via1", (8770, 4490, 8920, 4640), "vss", false),
                ("via1", (7730, 4490, 7880, 4640), "vss", false),
                ("m2", (7640, 3650, 7960, 3910), "a", false),
                ("via2", (6070, 7110, 6270, 7310), "a", false),
                ("via4", (5880, 3290, 6680, 4090), "vss", false),
                ("m1", (7670, 3620, 7930, 3940), "a", false),
                ("m2", (4480, 2850, 4680, 3250), "a", false),
                ("m4", (5690, 3100, 6870, 4280), "vss", false),
                ("m5", (5480, 2440, 7080, 4940), "vss", false),
                ("m1", (3890, 7040, 8890, 7240), "", false),
            ],
            statements: &[
                (&["b"], 1000, &[], "width(\"b\", 1000)"),
                (&["b", "vss"], 560, &[], "width((\"b\", \"vss\"), 560)"),
            ],
            answer: Ok(&[
                "width(\"b\", 1000): b's m2 at (2.26, 2.65)-(2.66, 3.05) um is 0.4 um wide, less than 1 um",
                "width((\"b\", \"vss\"), 560): b's m2 at (2.26, 2.65)-(2.66, 3.05) um is 0.4 um wide, less than 0.56 um",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("via4", (3350, 1820, 3610, 2080), "vss", false),
                ("via3", (3700, 3130, 3960, 3390), "b", false),
                ("via3", (3080, 3130, 3340, 3390), "b", false),
                ("m4", (3220, 1810, 3740, 2090), "vss", false),
                ("m1", (1260, 5810, 1520, 6370), "c", false),
                ("via3", (1840, 3130, 2100, 3390), "b", false),
                ("m2", (1130, 5950, 1650, 6230), "c", false),
                ("m4", (1640, 2930, 4160, 3590), "b", false),
                ("via1", (1260, 5960, 1520, 6220), "c", false),
                ("via3", (2460, 3130, 2720, 3390), "b", false),
                ("m5", (3260, 1310, 3700, 2590), "vss", false),
                ("m3", (390, 6550, 1190, 7350), "vdd", false),
            ],
            statements: &[(&["b", "vss"], 280, &[], "width((\"b\", \"vss\"), 280)")],
            answer: Ok(&[]),
        },
        WidenedCase {
            pdk: "sky130A",
            shapes: &[
                ("m4", (6450, 4920, 6850, 5320), "c", false),
                ("m1", (7120, 7180, 7320, 7460), "", false),
                ("via2", (5990, 2900, 6190, 3100), "a", false),
                ("via3", (2830, 4590, 3030, 4790), "vss", false),
                ("m1", (580, 7650, 840, 7970), "a", false),
                ("m3", (3660, 7595, 3980, 8345), "vdd", false),
                ("m3", (3725, 2105, 4055, 2835), "", false),
                ("m4", (3455, 7805, 4185, 8135), "vdd", false),
                ("m3", (1350, 2290, 2350, 7290), "a", false),
                ("m5", (7990, 4540, 8090, 9540), "c", false),
                ("m2", (1880, 2590, 6880, 3590), "vdd", false),
                ("m5", (7680, 3590, 12280, 4590), "vss", false),
                ("m4", (2565, 4525, 3295, 4855), "vss", false),
                ("via2", (6390, 2900, 6590, 3100), "a", false),
                ("via1", (635, 7735, 785, 7885), "a", false),
                ("via4", (7780, 3690, 8580, 4490), "vss", false),
                ("m2", (2590, 2670, 2890, 7670), "a", true),
                ("m3", (2770, 4315, 3090, 5065), "vss", false),
                ("m1", (3760, 2310, 4020, 2630), "", false),
                ("via2", (6790, 2900, 6990, 3100), "a", false),
                ("via3", (3720, 7870, 3920, 8070), "vdd", false),
                ("m2", (550, 7680, 870, 7940), "a", false),
                ("via1", (3815, 2395, 3965, 2545), "", false),
                ("m3", (5940, 2850, 7040, 3150), "a", false),
                ("via2", (3790, 2370, 3990, 2570), "", false),
                ("via4", (9580, 3690, 10380, 4490), "vss", false),
                ("via4", (11380, 3690, 12180, 4490), "vss", false),
                ("m2", (3705, 2330, 4075, 2610), "", false),
            ],
            statements: &[
                (&["a"], 560, &[], "width(\"a\", 560)"),
                (&["a", "c"], 280, &[], "width((\"a\", \"c\"), 280)"),
            ],
            answer: Ok(&[
                "width((\"a\", \"c\"), 280): c's m5 at (7.99, 4.54)-(8.09, 9.54) um is 0.1 um wide, less than 0.28 um",
            ]),
        },
        WidenedCase {
            pdk: "gf180mcuD",
            shapes: &[
                ("m3", (4110, 6050, 4670, 8050), "a", true),
                ("via2", (4220, 6300, 4480, 6560), "a", false),
                ("via2", (4700, 4860, 4960, 5120), "vdd", false),
                ("m5", (7280, 4890, 7720, 6170), "a", false),
                ("via1", (1590, 3560, 1850, 3820), "c", false),
                ("m3", (4900, 6270, 6900, 7270), "", false),
                ("m3", (4750, 7680, 5750, 7880), "vss", false),
                ("via1", (1690, 7930, 1950, 8190), "a", false),
                ("m3", (4120, 6200, 5200, 6660), "a", false),
                (
                    "via1",
                    (9223372036854775547, 0, 9223372036854775807, 260),
                    "a",
                    false,
                ),
                ("via1", (1070, 7930, 1330, 8190), "a", false),
                ("via2", (4840, 6300, 5100, 6560), "a", false),
                ("m1", (1590, 3410, 1850, 3970), "c", false),
                ("m2", (7720, 2610, 8000, 2810), "a", true),
                ("via2", (5520, 4860, 5780, 5120), "vdd", false),
                ("m3", (1580, 3430, 1860, 3950), "c", false),
                ("m2", (3430, 3570, 3950, 3850), "a", false),
                ("m1", (250, 7730, 2150, 8390), "a", false),
                ("via2", (1590, 3560, 1850, 3820), "c", false),
                ("m4", (7240, 5390, 7760, 5670), "a", false),
                ("via2", (3060, 4860, 3320, 5120), "vdd", false),
                (
                    "m2",
                    (9223372036854770807, 0, 9223372036854775807, 260),
                    "a",
                    false,
                ),
                ("via1", (450, 7930, 710, 8190), "a", false),
                ("via4", (7370, 5400, 7630, 5660), "a", false),
                ("m5", (1810, 170, 2110, 570), "a", false),
                ("m2", (4020, 6240, 9020, 6800), "", false),
                ("m2", (3260, 5570, 5260, 6370), "c", false),
                ("m2", (2860, 3790, 3660, 4190), "b", false),
                ("m1", (250, 6230, 450, 8230), "a", false),
                ("m3", (2860, 4660, 5980, 5320), "vdd", false),
                ("via2", (3560, 3580, 3820, 3840), "a", false),
                ("m4", (1410, 6960, 6410, 7960), "vdd", false),
                ("m2", (5750, 7480, 5950, 7880), "b", false),
                ("via2", (3880, 4860, 4140, 5120), "vdd", false),
                ("m3", (3550, 3450, 3830, 3970), "a", false),
                ("m2", (1460, 3550, 1980, 3830), "c", false),
            ],
            statements: &[
                (&["b", "vss"], 280, &[], "width((\"b\", \"vss\"), 280)"),
                (&["a"], 1000, &["m9"], "width(\"a\", 1000, layers=\"m9\")"),
            ],
            answer: Ok(&[
                "width((\"b\", \"vss\"), 280): vss's m3 at (4.75, 7.68)-(5.75, 7.88) um is 0.2 um wide, less than 0.28 um",
                "width(\"a\", 1000, layers=\"m9\"): a has no metal on m9 to size",
            ]),
        },
    ]
}

pub(super) fn cleared_cases() -> Vec<ClearedCase> {
    vec![
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vdd"),
                ("diff", (480, 1800, 1710, 2800), ""),
            ],
            rows: (-1000, -200, 10000, 4900),
            cells: &[
                ("r0", Err("vdd")),
                ("r1", Ok(&["M2", "M3", "M5"])),
                ("r2", Ok(&["M2"])),
            ],
            statements: &[
                (&["r2"], "keep_clear(\"r2\")"),
                (&["r1"], "keep_clear(\"r1\")"),
            ],
            devices: &[
                ("M1", ["vdd", "c", "c", "vdd"]),
                ("M2", ["b", "a", "b", "vss"]),
                ("M3", ["b", "c", "vss", "vss"]),
                ("M4", ["b", "c", "b", "vss"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("tap", (0, 0, 3000, 1000), "vdd", false),
                ("diff", (480, 1800, 1710, 2800), "", false),
                ("nwell", (230, 950, 1790, 2460), "vdd", false),
                ("m2", (4120, 4010, 5060, 4680), "b", false),
                ("m1", (4450, 1580, 6350, 2230), "vdd", false),
                ("nwell", (-140, 2240, 870, 2710), "vdd", false),
                ("m3", (3450, 1840, 6930, 2490), "", false),
                ("m5", (3540, 4370, 6930, 5160), "vdd", false),
            ]),
            answer: Ok(&[
                "the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.9 um, but 3 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vdd"),
                ("m2", (1320, 50, 3750, 1310), "c"),
            ],
            rows: (-1000, -200, 10000, 2100),
            cells: &[("r0", Err("vdd"))],
            statements: &[
                (
                    &["r0", "nowhere"],
                    "keep_clear(\"r0\", through=\"nowhere\")",
                ),
                (&["r0"], "keep_clear(\"r0\")"),
            ],
            devices: &[
                ("M1", ["a", "c", "a", "vss"]),
                ("M2", ["vdd", "vdd", "c", "vss"]),
                ("M3", ["vdd", "vdd", "vss", "vdd"]),
                ("M4", ["vdd", "vss", "vss", "vss"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: None,
            answer: Ok(&[
                "keep_clear(\"r0\", through=\"nowhere\"): no row named nowhere; the rows are r0",
                "keep_clear(\"r0\"): its rows hold no transistors, whose diffusion it keeps clear",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (50, 1800, 3680, 2800), ""),
                ("diff", (480, 3600, 1130, 4600), ""),
                ("m3", (3770, 3520, 5440, 3640), "c"),
                ("m1", (4220, -240, 6590, 1380), ""),
                ("nwell", (550, 1230, 1530, 1370), ""),
                ("m5", (800, -190, 3530, 890), ""),
            ],
            rows: (-1000, -200, 10000, 4900),
            cells: &[
                ("r0", Ok(&["M3"])),
                ("r1", Ok(&["M1", "M1", "M4"])),
                ("r2", Ok(&["M1", "M2", "M5"])),
            ],
            statements: &[(&["r2"], "keep_clear(\"r2\")")],
            devices: &[
                ("M1", ["vdd", "vdd", "b", "vdd"]),
                ("M2", ["c", "a", "b", "vss"]),
                ("M3", ["vdd", "vdd", "a", "vdd"]),
                ("M4", ["vss", "a", "c", "vss"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: None,
            answer: Ok(&[
                "the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.9 um, but 3 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (90, 0, 2540, 1000), ""),
                ("diff", (540, 1000, 2870, 2000), ""),
                ("tap", (0, 2500, 3000, 3500), "vdd"),
            ],
            rows: (-1000, -200, 10000, 4300),
            cells: &[
                ("r0", Ok(&["M1", "M2", "M1"])),
                ("r1", Ok(&["M1", "M3"])),
                ("r2", Err("vdd")),
            ],
            statements: &[(&["r1", "r2"], "keep_clear(\"r1\", through=\"r2\")")],
            devices: &[
                ("M1", ["b", "vss", "a", "vdd"]),
                ("M2", ["a", "a", "vss", "vdd"]),
                ("M3", ["b", "vss", "b", "vss"]),
                ("M4", ["vss", "b", "vss", "vdd"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("diff", (90, 0, 2540, 1000), "", false),
                ("diff", (540, 1000, 2870, 2000), "", false),
                ("tap", (0, 2500, 3000, 3500), "vdd", false),
                ("m3", (4230, -110, 7880, 940), "b", false),
            ]),
            answer: Ok(&[
                "the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.3 um, but 3 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (530, 0, 2180, 1000), ""),
                ("diff", (240, 1800, 2380, 2800), ""),
                ("diff", (410, 3600, 2230, 4600), ""),
            ],
            rows: (-1000, -200, 10000, 5400),
            cells: &[
                ("r0", Ok(&["M5", "M5", "M4"])),
                ("r1", Ok(&["M4", "M3"])),
                ("r2", Ok(&["M5", "M4"])),
            ],
            statements: &[(
                &["r0", "nowhere"],
                "keep_clear(\"r0\", through=\"nowhere\")",
            )],
            devices: &[
                ("M2", ["vss", "vss", "b", "vdd"]),
                ("M3", ["a", "c", "a", "vdd"]),
                ("M4", ["vss", "vdd", "vdd", "vdd"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("diff", (530, 0, 2180, 1000), "", false),
                ("diff", (240, 1800, 2380, 2800), "", false),
                ("diff", (410, 3600, 2230, 4600), "", false),
            ]),
            answer: Ok(&[
                "keep_clear(\"r0\", through=\"nowhere\"): no row named nowhere; the rows are r0, r1, r2",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (730, 0, 3280, 1000), ""),
                ("diff", (840, 1800, 4230, 2800), ""),
                ("tap", (0, 3600, 3000, 4600), "vdd"),
            ],
            rows: (-1000, -200, 10000, 4900),
            cells: &[("r0", Ok(&["M3"])), ("r1", Ok(&["M5"])), ("r2", Err("vdd"))],
            statements: &[
                (&["r1"], "keep_clear(\"r1\")"),
                (&["r1", "r2"], "keep_clear(\"r1\", through=\"r2\")"),
            ],
            devices: &[
                ("M2", ["vss", "vdd", "c", "vss"]),
                ("M3", ["vss", "vdd", "b", "vdd"]),
                ("M4", ["vdd", "vss", "vss", "vdd"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("diff", (730, 0, 3280, 1000), "", false),
                ("diff", (840, 1800, 4230, 2800), "", false),
                ("tap", (0, 3600, 3000, 4600), "vdd", false),
                ("m3", (4970, 2580, 5070, 3820), "vss", false),
                ("m1", (3360, -270, 6480, 1620), "vss", false),
            ]),
            answer: Ok(&[
                "keep_clear(\"r1\", through=\"r2\"): m1 of vss crosses its span, its rows' diffusion from x = 0.73 to 4.23 um and its rows from y = 0 to 2.8 um, where only its own nets' metal may",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (80, 0, 2920, 1000), ""),
                ("tap", (0, 2000, 3000, 3000), "vss"),
            ],
            rows: (-1000, -200, 10000, 3800),
            cells: &[("r0", Ok(&["M5"])), ("r1", Ok(&["M3"])), ("r2", Err("vss"))],
            statements: &[(&["r2"], "keep_clear(\"r2\")")],
            devices: &[
                ("M1", ["b", "vdd", "b", "vss"]),
                ("M2", ["vdd", "c", "b", "vdd"]),
                ("M3", ["c", "c", "a", "vss"]),
                ("M4", ["vss", "vss", "a", "vss"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("diff", (80, 0, 2920, 1000), "", false),
                ("tap", (0, 2000, 3000, 3000), "vss", false),
                ("m1", (220, 1330, 1910, 1520), "b", false),
                ("m1", (4910, 3010, 6210, 3260), "c", false),
                ("m3", (2480, 410, 6280, 630), "b", false),
                ("m2", (1440, 1450, 4240, 2580), "c", false),
                ("m1", (4670, 2770, 7140, 4160), "vss", false),
            ]),
            answer: Ok(&[
                "the rows' diffusion and taps are in 2 bands from y = -0.2 to 3.8 um, but 3 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[("diff", (980, 0, 3680, 1000), "")],
            rows: (-1000, -200, 10000, 2100),
            cells: &[("r0", Ok(&["M2"]))],
            statements: &[
                (&["r0"], "keep_clear(\"r0\")"),
                (&["r0"], "keep_clear(\"r0\")"),
            ],
            devices: &[
                ("M1", ["c", "c", "c", "vdd"]),
                ("M2", ["c", "b", "a", "vdd"]),
                ("M3", ["vss", "c", "c", "vdd"]),
                ("M4", ["c", "c", "a", "vdd"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("diff", (980, 0, 3680, 1000), "", false),
                ("m2", (3350, 990, 6040, 2730), "vss", false),
                ("m5", (120, 100, 1590, 1830), "vss", false),
                ("m2", (4770, -310, 7610, 1660), "c", false),
                ("li", (4940, -270, 7580, 820), "vss", false),
                ("m5", (3540, 820, 5650, 1940), "a", false),
            ]),
            answer: Ok(&[
                "keep_clear(\"r0\"): m2 of vss and m5 of vss crosses its span, its rows' diffusion from x = 0.98 to 3.68 um and its rows from y = 0 to 1 um, where only its own nets' metal may",
                "keep_clear(\"r0\"): m2 of vss and m5 of vss crosses its span, its rows' diffusion from x = 0.98 to 3.68 um and its rows from y = 0 to 1 um, where only its own nets' metal may",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vss"),
                ("tap", (0, 1000, 3000, 2000), "vdd"),
                ("m2", (2480, -100, 5870, 160), "a"),
            ],
            rows: (-1000, -200, 10000, 3100),
            cells: &[("r0", Err("vss")), ("r1", Err("vdd"))],
            statements: &[
                (&["r0", "r1"], "keep_clear(\"r0\", through=\"r1\")"),
                (&["r1"], "keep_clear(\"r1\")"),
            ],
            devices: &[
                ("M1", ["c", "vss", "a", "vdd"]),
                ("M2", ["vss", "a", "b", "vss"]),
                ("M3", ["vdd", "vdd", "vdd", "vdd"]),
                ("M4", ["vdd", "vss", "vdd", "vdd"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: None,
            answer: Ok(&[
                "the rows' diffusion and taps are in 1 bands from y = -0.2 to 3.1 um, but 2 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vss"),
                ("diff", (500, 1800, 4410, 2800), ""),
                ("diff", (160, 3600, 3420, 4600), ""),
                ("tap", (0, 5400, 3000, 6400), "vdd"),
                ("m4", (3480, 4190, 4700, 5230), "a"),
            ],
            rows: (-1000, -200, 10000, 7500),
            cells: &[
                ("r0", Err("vss")),
                ("r1", Ok(&["M2", "M2", "M4"])),
                ("r2", Ok(&["M5", "M1"])),
                ("r3", Err("vdd")),
            ],
            statements: &[
                (&["r3"], "keep_clear(\"r3\")"),
                (&["r3"], "keep_clear(\"r3\")"),
            ],
            devices: &[
                ("M1", ["a", "vss", "a", "vss"]),
                ("M2", ["vss", "vdd", "c", "vss"]),
                ("M3", ["b", "vdd", "vss", "vss"]),
                ("M4", ["b", "vss", "vss", "vss"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: None,
            answer: Ok(&[
                "keep_clear(\"r3\"): its rows hold no transistors, whose diffusion it keeps clear",
                "keep_clear(\"r3\"): its rows hold no transistors, whose diffusion it keeps clear",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vdd"),
                ("diff", (990, 1500, 4340, 2500), ""),
                ("diff", (100, 3100, 200, 3200), ""),
                ("m2", (4190, 400, 6510, 580), ""),
                ("m1", (-180, 2300, 2640, 3340), "a"),
                ("m4", (4450, 630, 4630, 1650), "a"),
                ("m4", (4530, 1630, 6250, 2410), "b"),
                ("li", (240, 2700, 2780, 4010), ""),
                ("nwell", (3380, -110, 5740, 840), "b"),
            ],
            rows: (-1000, -200, 10000, 3300),
            cells: &[("r0", Err("vdd")), ("r1", Ok(&["M3"]))],
            statements: &[(&["r0", "r1"], "keep_clear(\"r0\", through=\"r1\")")],
            devices: &[
                ("M1", ["c", "vdd", "c", "vss"]),
                ("M2", ["vss", "a", "vss", "vdd"]),
                ("M3", ["c", "b", "vdd", "vdd"]),
                ("M4", ["a", "vdd", "a", "vdd"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: None,
            answer: Ok(&[
                "the rows' diffusion and taps are in 3 bands from y = -0.2 to 3.3 um, but 2 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vdd"),
                ("diff", (990, 1000, 1740, 2000), ""),
            ],
            rows: (-1000, -200, 10000, 2800),
            cells: &[("r0", Err("vdd")), ("r1", Ok(&["M1", "M2", "M1"]))],
            statements: &[
                (&["r1"], "keep_clear(\"r1\")"),
                (&["r1"], "keep_clear(\"r1\")"),
            ],
            devices: &[
                ("M1", ["vdd", "c", "a", "vss"]),
                ("M2", ["vdd", "b", "c", "vss"]),
                ("M3", ["vdd", "b", "vdd", "vdd"]),
                ("M4", ["c", "a", "vss", "vss"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("tap", (0, 0, 3000, 1000), "vdd", false),
                ("diff", (990, 1000, 1740, 2000), "", false),
                ("m2", (4400, 2400, 7520, 3130), "b", false),
            ]),
            answer: Ok(&[
                "the rows' diffusion and taps are in 1 bands from y = -0.2 to 2.8 um, but 2 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vdd"),
                ("m1", (1150, 680, 3090, 810), "vss"),
                ("m2", (1360, 430, 2130, 1470), "vss"),
                ("m5", (1000, 480, 3990, 900), ""),
                ("m5", (-60, 580, 3580, 1780), "a"),
                ("m2", (2060, 1340, 4530, 1790), "c"),
            ],
            rows: (-1000, -200, 10000, 1800),
            cells: &[("r0", Err("vdd"))],
            statements: &[
                (&["r0"], "keep_clear(\"r0\")"),
                (
                    &["r0", "nowhere"],
                    "keep_clear(\"r0\", through=\"nowhere\")",
                ),
            ],
            devices: &[
                ("M1", ["c", "a", "c", "vss"]),
                ("M2", ["c", "a", "c", "vss"]),
                ("M3", ["vdd", "vdd", "a", "vss"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: None,
            answer: Ok(&[
                "keep_clear(\"r0\"): its rows hold no transistors, whose diffusion it keeps clear",
                "keep_clear(\"r0\", through=\"nowhere\"): no row named nowhere; the rows are r0",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (460, 0, 1140, 1000), ""),
                ("diff", (120, 1800, 2210, 2800), ""),
                ("tap", (0, 3600, 3000, 4600), "vdd"),
                ("diff", (590, 4600, 4020, 5600), ""),
            ],
            rows: (-1000, -200, 10000, 6700),
            cells: &[
                ("r0", Ok(&["M5", "M4"])),
                ("r1", Ok(&["M5", "M2", "M2"])),
                ("r2", Err("vdd")),
                ("r3", Ok(&["M2", "M3", "M5"])),
            ],
            statements: &[
                (&["r1", "r2"], "keep_clear(\"r1\", through=\"r2\")"),
                (&["r2", "r3"], "keep_clear(\"r2\", through=\"r3\")"),
            ],
            devices: &[
                ("M1", ["a", "a", "vss", "vss"]),
                ("M2", ["b", "vss", "vdd", "vdd"]),
                ("M3", ["a", "b", "b", "vdd"]),
                ("M4", ["b", "b", "a", "vdd"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("diff", (460, 0, 1140, 1000), "", false),
                ("diff", (120, 1800, 2210, 2800), "", false),
                ("tap", (0, 3600, 3000, 4600), "vdd", false),
                ("diff", (590, 4600, 4020, 5600), "", false),
                ("nwell", (330, 2510, 3480, 4340), "vss", false),
                ("m1", (1550, 250, 3500, 1990), "c", false),
                ("m5", (4500, -150, 7290, 1620), "", false),
            ]),
            answer: Ok(&[
                "the rows' diffusion and taps are in 3 bands from y = -0.2 to 6.7 um, but 4 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (240, 0, 4020, 1000), ""),
                ("diff", (750, 1500, 4100, 2500), ""),
                ("diff", (160, 3300, 1600, 4300), ""),
                ("diff", (100, 5200, 200, 5300), ""),
                ("m1", (1900, 3370, 4870, 4050), "b"),
            ],
            rows: (-1000, -200, 10000, 5400),
            cells: &[
                ("r0", Ok(&["M1"])),
                ("r1", Ok(&["M1", "M1", "M3"])),
                ("r2", Ok(&["M2"])),
            ],
            statements: &[(&["r1"], "keep_clear(\"r1\")")],
            devices: &[
                ("M1", ["vdd", "c", "c", "vdd"]),
                ("M2", ["b", "b", "b", "vss"]),
                ("M3", ["vdd", "vss", "c", "vdd"]),
                ("M4", ["vdd", "c", "vss", "vss"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: None,
            answer: Ok(&[
                "the rows' diffusion and taps are in 4 bands from y = -0.2 to 5.4 um, but 3 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[("tap", (0, 0, 3000, 1000), "vss")],
            rows: (-1000, -200, 10000, 1300),
            cells: &[("r0", Err("vss"))],
            statements: &[
                (&["r0"], "keep_clear(\"r0\")"),
                (&["r0"], "keep_clear(\"r0\")"),
            ],
            devices: &[
                ("M1", ["vdd", "c", "vdd", "vss"]),
                ("M2", ["vss", "c", "c", "vdd"]),
                ("M3", ["vdd", "b", "vdd", "vdd"]),
                ("M4", ["b", "vdd", "a", "vdd"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("tap", (0, 0, 3000, 1000), "vss", false),
                ("m4", (4800, 610, 5400, 2550), "vss", false),
                ("m3", (3970, 580, 6840, 2480), "vss", false),
                ("m1", (1050, -250, 3680, 1550), "a", false),
            ]),
            answer: Ok(&[
                "keep_clear(\"r0\"): its rows hold no transistors, whose diffusion it keeps clear",
                "keep_clear(\"r0\"): its rows hold no transistors, whose diffusion it keeps clear",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (290, 0, 1090, 1000), ""),
                ("tap", (0, 1800, 3000, 2800), "vdd"),
                ("tap", (0, 3600, 3000, 4600), "vdd"),
                ("diff", (500, 4600, 2240, 5600), ""),
            ],
            rows: (-1000, -200, 10000, 6400),
            cells: &[
                ("r0", Ok(&["M3"])),
                ("r1", Err("vdd")),
                ("r2", Err("vdd")),
                ("r3", Ok(&["M1"])),
            ],
            statements: &[(&["r2", "r3"], "keep_clear(\"r2\", through=\"r3\")")],
            devices: &[
                ("M1", ["vdd", "c", "c", "vss"]),
                ("M2", ["a", "b", "vdd", "vdd"]),
                ("M3", ["vdd", "vss", "c", "vss"]),
                ("M4", ["c", "a", "a", "vdd"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("diff", (290, 0, 1090, 1000), "", false),
                ("tap", (0, 1800, 3000, 2800), "vdd", false),
                ("tap", (0, 3600, 3000, 4600), "vdd", false),
                ("diff", (500, 4600, 2240, 5600), "", false),
                ("m4", (3600, 950, 4650, 2240), "c", false),
                ("m4", (1120, 5340, 1900, 6900), "a", false),
                ("m4", (50, 1950, 1700, 3770), "vss", false),
            ]),
            answer: Ok(&[
                "the rows' diffusion and taps are in 3 bands from y = -0.2 to 6.4 um, but 4 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("diff", (330, 0, 1890, 1000), ""),
                ("diff", (850, 1000, 3520, 2000), ""),
            ],
            rows: (-1000, -200, 10000, 2800),
            cells: &[("r0", Ok(&["M2", "M3"])), ("r1", Ok(&["M4", "M5"]))],
            statements: &[
                (&["r0"], "keep_clear(\"r0\")"),
                (&["r1"], "keep_clear(\"r1\")"),
            ],
            devices: &[
                ("M1", ["vdd", "b", "vss", "vss"]),
                ("M2", ["b", "b", "b", "vdd"]),
                ("M3", ["vdd", "vss", "b", "vdd"]),
                ("M4", ["vss", "b", "vss", "vss"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("diff", (330, 0, 1890, 1000), "", false),
                ("diff", (850, 1000, 3520, 2000), "", false),
                ("nwell", (3040, 940, 6400, 1130), "a", false),
                ("li", (4790, -200, 8010, 1330), "c", false),
                ("m2", (4260, 1470, 4830, 2450), "", false),
                ("li", (1000, 1770, 1920, 3680), "a", false),
                ("m1", (180, 460, 2960, 2330), "vdd", false),
                ("m2", (530, 180, 3160, 1400), "vdd", false),
            ]),
            answer: Ok(&[
                "the rows' diffusion and taps are in 1 bands from y = -0.2 to 2.8 um, but 2 rows are placed, so the rows kept clear can't be found",
            ]),
        },
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vdd"),
                ("tap", (0, 1800, 3000, 2800), "vss"),
                ("diff", (270, 3600, 2940, 4600), ""),
                ("m1", (4670, 1570, 5410, 2460), "a"),
                ("m2", (3930, 3510, 7880, 4420), "b"),
                ("nwell", (1400, 1440, 3580, 3410), ""),
                ("m4", (90, -130, 770, 800), ""),
                ("m2", (4810, 4130, 6730, 4390), "vdd"),
            ],
            rows: (-1000, -200, 10000, 5400),
            cells: &[("r0", Err("vdd")), ("r1", Err("vss")), ("r2", Ok(&["M2"]))],
            statements: &[
                (&["r2"], "keep_clear(\"r2\")"),
                (&["r2"], "keep_clear(\"r2\")"),
                (&[], "clear()"),
            ],
            devices: &[
                ("M1", ["a", "b", "vdd", "vdd"]),
                ("M2", ["vss", "a", "vss", "vss"]),
                ("M3", ["vss", "b", "vss", "vdd"]),
                ("M4", ["b", "b", "a", "vss"]),
            ],
            layers: &["m1", "m2", "m3", "m4", "m5"],
            metal: None,
            answer: Err(("IndexError", "list index out of range")),
        },
        ClearedCase {
            shapes: &[
                ("tap", (0, 0, 3000, 1000), "vdd"),
                ("diff", (100, 1900, 200, 2000), ""),
            ],
            rows: (-1000, -200, 10000, 2100),
            cells: &[("r0", Err("vdd"))],
            statements: &[],
            devices: &[
                ("M1", ["c", "vdd", "b", "vdd"]),
                ("M2", ["a", "c", "a", "vss"]),
                ("M3", ["vdd", "b", "vss", "vss"]),
            ],
            layers: &["li", "m1", "m2", "m3", "m4", "m5"],
            metal: Some(&[
                ("tap", (0, 0, 3000, 1000), "vdd", false),
                ("diff", (100, 1900, 200, 2000), "", false),
                ("m5", (3790, -390, 6550, 650), "vdd", false),
            ]),
            answer: Ok(&[]),
        },
    ]
}

#[test]
fn a_pad_at_the_matched_figure_is_a_pad_and_past_it_a_wire() {
    // The old techniques_test.py's `ArrayPadTest`: a width's check counts metal no
    // bigger than an array's cuts and the PDK's figure for a matched
    // device's cuts, 0.12 um, as their pad, not a wire; metal past it is a
    // wire.
    let tech = tech("gf180mcuD");
    let metal_of = |layer: &'static str, rect: Rect| Metal {
        layer,
        rect,
        net: "n",
        relaxed_strip: false,
        layer_read: true,
        net_read: true,
    };
    let cuts = [
        metal_of("via1", Rect::new(0, 0, 260, 260)),
        metal_of("via1", Rect::new(520, 0, 780, 260)),
    ];
    let words = r#"width("n", 1000, layers="m2")"#;
    let found = |grown: i64| {
        let mut shapes = cuts.to_vec();
        shapes.push(metal_of(
            "m2",
            Rect::new(-grown, -grown, 780 + grown, 260 + grown),
        ));
        let statement = Widened {
            nets: vec!["n".to_owned()],
            nm: 1000,
            layers: vec!["m2".to_owned()],
        };
        narrow_wires(&tech, &shapes, &[statement], &mut |_| Ok(()), &mut |_| {
            Ok::<_, Infallible>(words.to_owned())
        })
        .expect("no refusal")
    };
    // At the figure, the pad of its cuts, so that the net has no wire on m2
    // for the width to size.
    assert_eq!(
        found(120),
        vec![format!("{words}: n has no wire on m2 to size")]
    );
    // Past it, a wire, 0.52 um wide.
    assert_eq!(
        found(130),
        vec![format!(
            "{words}: n's m2 at (-0.13, -0.13)-(0.91, 0.39) um is 0.52 um wide, less than 1 um"
        )]
    );
}
