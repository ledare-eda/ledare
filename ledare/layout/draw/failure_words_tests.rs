// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `failure_words`: its numbers as Python writes them,
// which failure_words_test.py holds, with every text, to the Python's own.

use super::*;
use conflicts::KeptParts;
use expansion_rust_proto::ledare::stick::{FrameIndex, Origin, TrackIndex, WireIndex};
use failures::Lead;

#[test]
fn ints_of_any_size_divide_as_python_divides_them() {
    assert_eq!(true_divide_big(&BigInt::from(1500), 1000), Some(1.5));
    // Past i128: 10^40 / 1000 is 10^37, and 2^200 / 1000 the nearest float.
    let big: BigInt = "10000000000000000000000000000000000000000"
        .parse()
        .expect("int");
    assert_eq!(true_divide_big(&big, 1000), Some(1e37));
    let power = BigInt::from(1) << 200;
    assert_eq!(true_divide_big(&power, 1000), Some(2f64.powi(200) / 1000.0));
    assert_eq!(
        true_divide_big(&-power, 1000),
        Some(-(2f64.powi(200) / 1000.0))
    );
    // Past a float's range: None, Python's OverflowError.
    assert_eq!(true_divide_big(&(BigInt::from(1) << 1100), 1000), None);
}

#[test]
fn lengths_and_figures_are_written_as_python_writes_them() {
    assert_eq!(um(280), "0.28");
    assert_eq!(um(-5), "-0.005");
    assert_eq!(um_big(&BigInt::from(4156)), "4.156");
    assert_eq!(um_big(&BigInt::from(1000)), "1");
    assert_eq!(um_big(&BigInt::from(0)), "0");
    assert_eq!(um_big(&BigInt::from(-1)), "-0.001");
    assert_eq!(positional("110.0"), "110");
    assert_eq!(positional("1e-09"), "0.000000001");
    assert_eq!(positional("1.798e+308"), format!("1798{}", "0".repeat(305)));
    assert_eq!(positional("inf"), "inf");
    assert_eq!(exact(10.0), "10");
    assert_eq!(rounded(1234.5678), "1235");
}

#[test]
fn order_counts_past_64_bits_are_written_whole() {
    // Python's ints don't wrap: two groups of i64::MAX pairs each are
    // 18446744073709551614 order choices, and five, the two past the first
    // three counted together, as many again.
    let group = |first: ItemKind, second: ItemKind| OrderKinds {
        first,
        second,
        pairs: i64::MAX,
        relations: 1,
    };
    let two = OpenChoices {
        order_kinds: vec![
            group(ItemKind::Pin, ItemKind::Via),
            group(ItemKind::Via, ItemKind::Via),
        ],
        ..Default::default()
    };
    assert!(
        left_open(&two).starts_with("the pass left open 18446744073709551614 order choices"),
        "{}",
        left_open(&two)
    );
    let five = OpenChoices {
        order_kinds: [
            ItemKind::Pin,
            ItemKind::Junction,
            ItemKind::Via,
            ItemKind::Boundary,
            ItemKind::Segment,
        ]
        .into_iter()
        .map(|kind| group(kind, kind))
        .collect(),
        ..Default::default()
    };
    let said = left_open(&five);
    assert!(
        said.contains("46116860184273879035 order choices"),
        "{said}"
    );
    assert!(
        said.contains("18446744073709551614 between other items"),
        "{said}"
    );
}

#[test]
fn a_places_line_is_found_without_reading_the_text_before_it() {
    // 16,000 names, each on a line of its own: the positions read the text
    // once to find its lines, and then each name's line up to it, where
    // reading the text before each name read it 16,000 times over.
    const N: usize = 16_000;
    let mut text = String::new();
    let mut expanded = Expanded::default();
    for at in 0..N {
        let start = text.len() as u32;
        text.push_str(&format!("  n{at}\n"));
        expanded.provenance.push(Origin {
            name: format!("n{at}"),
            start: start + 2,
            end: text.len() as u32 - 1,
            what: "a name".to_string(),
            ..Default::default()
        });
    }
    let names: Vec<String> = (0..N).map(|at| format!("n{at}.x")).collect();
    READ.with(|read| read.set(0));
    let said = located(
        &Failure::Unanchored(names),
        &expanded,
        text.as_bytes(),
        "b.stk",
        "diagram",
    )
    .expect("located");
    assert!(said.contains("n15999.x (b.stk:16000:3)"));
    let read = READ.with(|read| read.get());
    assert!(read <= 2 * text.len(), "{read} of {}", text.len());
}

#[test]
fn each_name_named_again_is_compared_once() {
    // 8,000 points, each named twice, by its x and its y: the second of
    // each compared with the first, and a few more with a name whose hash's
    // tag is the same, where a scan of the names kept compared each with
    // every one before it, 32,000,000.
    const N: usize = 8_000;
    let mut text = String::new();
    let mut expanded = Expanded::default();
    for at in 0..N {
        let start = text.len() as u32;
        text.push_str(&format!("n{at}\n"));
        expanded.provenance.push(Origin {
            name: format!("n{at}"),
            start,
            end: start + 1,
            what: "a point".to_string(),
            ..Default::default()
        });
    }
    let names: Vec<String> = (0..N)
        .flat_map(|at| [format!("n{at}.x"), format!("n{at}.y")])
        .collect();
    COMPARED.with(|compared| compared.set(0));
    located(
        &Failure::Unanchored(names),
        &expanded,
        text.as_bytes(),
        "b.stk",
        "diagram",
    )
    .expect("located");
    let compared = COMPARED.with(|compared| compared.get());
    assert!((N..=2 * N).contains(&compared), "{compared}");
}

#[test]
fn a_work_limit_that_names_nothing_placed_still_says_where_the_choices_are() {
    // A pass that left only gaps open names no item to place, and a
    // diagram's words say where what a drawing chose is all the same, where
    // a script's, which writes no such record, and the single-cut pass's,
    // whose solve no statement of a gap shrinks, say nothing more.
    let failure = |pass: Pass| Failure::WorkLimit {
        pass,
        limited: Limited {
            what: "the wire length".to_string(),
            limit: Limit::Work(10.0),
            spent: Vec::new(),
        },
        open: Some(OpenChoices {
            row_gaps: 2,
            ..Default::default()
        }),
    };
    let said = |pass: Pass, writer: &str| {
        located(&failure(pass), &Expanded::default(), b"", "b.stk", writer).expect("located")
    };
    let plain = text(&failure(Pass::Decide));
    assert_eq!(
        said(Pass::Decide, "diagram"),
        format!(
            "{plain}\nWhat a version of the diagram that drew chose is in `bazel build \
             :<block>_<pdk>_choices`, with the statement that states each as chosen where it \
             has one: a gap as `exact_gap(ground, m1, 515)` where its bands or frames are \
             labelled. `bazel run :<block>_stick_pin -- --pdk=<pdk>` draws the diagram at \
             raised limits and writes those statements into it, under a switch, where they \
             draw the same cell."
        )
    );
    assert_eq!(said(Pass::Decide, "script"), plain);
    let single = text(&failure(Pass::SingleCut));
    assert_eq!(said(Pass::SingleCut, "diagram"), single);
    assert!(
        !single.contains("each gap between rows") && single.contains("draw a large layout"),
        "{single}"
    );
}

#[test]
fn a_gap_statements_place_is_read_as_python_reads_it() {
    // `_statement`: a call closed on its line, one wrapped over lines with
    // a string's bracket, one whose bracket is on the next line, which is
    // no call of its line, a line of a separating comma, and a call of
    // calls and of a string's escaped quote; each line by its number, of
    // the file named alone, as `int` reads it.
    let text = b"a(1)\n  b(\n    \")\",\n  ),\nc\n(d)\n  e,\nn(a(1), 'x\\')', [2]),\n";
    let source = Source::new(text);
    let at = |gap: &str| {
        statement(gap, "b.stk", &source)
            .map(|p| std::str::from_utf8(&text[p.start..p.end]).unwrap())
    };
    assert_eq!(at("b.stk:1"), Some("a(1)"));
    assert_eq!(at("b.stk:2"), Some("b(\n    \")\",\n  )"));
    assert_eq!(at("b.stk:5"), Some("c"));
    assert_eq!(at("b.stk:7"), Some("e"));
    assert_eq!(at("b.stk:8"), Some("n(a(1), 'x\\')', [2])"));
    // Leading ASCII zeros parse cleanly; non-ASCII digits and u64 overflow
    // return None rather than saturating or raising ValueError.
    assert_eq!(at("b.stk:0001"), Some("a(1)"));
    assert_eq!(at(&format!("b.stk:{}1", "0".repeat(30))), Some("a(1)"));
    let overflow = "18446744073709551616";
    let many_ones = "1".repeat(4301);
    let four_thousand = "1".repeat(4300);
    for gap in [
        "o.stk:1",
        "b.stk:",
        "b.stk:x",
        "b.stk:0",
        "b.stk:10",
        "b.stk",
        "",
        "b.stk:\u{0661}",
        "b.stk:\u{b2}",
        "b.stk:+1",
        "b.stk:1_0",
        &format!("b.stk:{overflow}"),
        &format!("b.stk:{many_ones}"),
        &format!("b.stk:{four_thousand}"),
    ] {
        assert_eq!(at(gap), None, "{gap}");
    }
    assert_eq!(source_line(&format!("b.stk:{overflow}"), "b.stk"), None);
    assert_eq!(
        source_line("b.stk:18446744073709551615", "b.stk"),
        Some(u64::MAX)
    );
}

#[test]
fn a_calls_bracket_is_looked_for_on_its_line_alone() {
    // A line of no bracket before 100,000 lines of them: its place is its
    // line, found without reading the text after it.
    let mut text = b"exact_gap\n".to_vec();
    text.extend(b"(x)\n".repeat(100_000));
    let source = Source::new(&text);
    assert_eq!(call_end(&source, 0, 9), None);
    let place = statement("b.stk:1", "b.stk", &source).expect("placed");
    assert_eq!((place.start, place.end), (0, 9));
}

#[test]
fn the_statements_calls_are_scanned_once() {
    // 64 statements, each after a triple-quoted string's last line that
    // brackets open, the first of a string to the scan that starts there,
    // before 100,000 bytes: each statement's place found of one scan of the
    // text, where scanning from each read the text to its end 64 times over
    // (commit 2e3a464f4).
    const N: usize = 64;
    let mut text = String::new();
    for _ in 0..N {
        text.push_str("        ((((((((((\"\"\"), exact_gap(a, b, 0),\n");
    }
    text.push_str(&" ".repeat(100_000));
    let source = Source::new(text.as_bytes());
    SCANNED.with(|scanned| scanned.set(0));
    for line in 1..=N {
        let gap = format!("b.stk:{line}");
        let place = statement(&gap, "b.stk", &source).expect("placed");
        assert!(place.start < place.end);
    }
    let scanned = SCANNED.with(|scanned| scanned.get());
    assert!(scanned <= 8 * text.len(), "{scanned} of {}", text.len());
}

/// `_call_end` as diagram.py scans, from `start`, a reference for the
/// index of calls.
fn scanned_call_end(text: &[u8], start: usize) -> Option<usize> {
    fn string_end(text: &[u8], mut at: usize, quote: &[u8]) -> Option<usize> {
        while at < text.len() {
            if text[at] == b'\\' {
                at += 2;
                continue;
            }
            if text[at..].starts_with(quote) {
                return Some(at + quote.len());
            }
            at += 1;
        }
        None
    }
    let opened = start + text[start..].iter().position(|&b| b == b'(')?;
    let mut depth = 0;
    let mut at = opened;
    while at < text.len() {
        if text[at..].starts_with(b"\"\"\"") || text[at..].starts_with(b"'''") {
            at = string_end(text, at + 3, &text[at..at + 3])?;
            continue;
        }
        let byte = text[at];
        if byte == b'"' || byte == b'\'' {
            at = string_end(text, at + 1, &text[at..=at])?;
            continue;
        }
        if b"([{".contains(&byte) {
            depth += 1;
        } else if b")]}".contains(&byte) {
            depth -= 1;
            if depth == 0 {
                return Some(at + 1);
            }
        }
        at += 1;
    }
    None
}

#[test]
fn the_index_of_calls_closes_them_as_the_scan_does() {
    // Seeded texts of brackets, quotes, backslashes and letters, on one
    // line: from each `(`, where the index closes its call, as the scan
    // that diagram.py's `_call_end` makes closes it.
    let alphabet = b"(([{)]}'\"\\x ";
    let mut state: u64 = 0x6e2;
    let mut next = |n: usize| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize % n
    };
    let mut compared = 0;
    for _ in 0..3000 {
        let length = next(40);
        let text: Vec<u8> = (0..length)
            .map(|_| alphabet[next(alphabet.len())])
            .collect();
        let source = Source::new(&text);
        for start in 0..text.len() {
            if text[start] == b'(' {
                assert_eq!(
                    call_end(&source, start, text.len()),
                    scanned_call_end(&text, start),
                    "{:?} from {start}",
                    String::from_utf8_lossy(&text)
                );
                compared += 1;
            }
        }
    }
    assert!(compared > 5_000, "{compared}");
}

/// Two rows' gate straps of `net` that take a via each, as the expansion
/// records them (`Expanded.apart`), its words naming the net.
fn apart_joins(net: &str) -> expansion_rust_proto::ledare::stick::ApartJoins {
    let shapes = |row: &str| {
        vec![
            format!("t.{net}/{row}.{net}.gate.1.via"),
            format!("t.{net}/{row}.{net}.gate.1.escape"),
        ]
    };
    expansion_rust_proto::ledare::stick::ApartJoins {
        upper: shapes("upper"),
        lower: shapes("lower"),
        layers: vec!["m1".to_string(), "via1".to_string()],
        words: format!("{net}'s joins."),
        ..Default::default()
    }
}

/// The proof's lacking of a separation between `first` and `second`, on m1.
fn unseparated(first: &str, second: &str) -> Lacking {
    Lacking::Unseparated(failures::Unseparated {
        first: first.to_string(),
        first_layer: "m1".to_string(),
        first_net: "g".to_string(),
        second: second.to_string(),
        second_layer: "m1".to_string(),
        second_net: "g".to_string(),
        by: By::None,
        gap: 0,
        statement: String::new(),
        one_net: true,
    })
}

/// A listed pair of the proof's, a separation where `unseparated`.
fn lack(first: &str, second: &str, unseparated: bool) -> failures::Lack {
    failures::Lack {
        first: first.to_string(),
        first_layer: "m1".to_string(),
        second: second.to_string(),
        second_layer: "m1".to_string(),
        first_fill: String::new(),
        second_fill: String::new(),
        ruled_out: false,
        unseparated,
    }
}

#[test]
fn a_records_words_follow_a_separation_between_one_joins_escape_and_the_others_via() {
    let expanded = Expanded {
        apart: vec![apart_joins("g"), apart_joins("h")],
        ..Default::default()
    };
    let unproven = |lacking: Lacking, lacks: Vec<failures::Lack>| Unproven {
        lacking,
        lacks,
        others: 0,
        ruled_out: None,
    };
    // An escape against the other join's via, either way round, as the
    // lowering lacked them for matched straps 550 nm apart under an m2
    // wire before the expansion counted their pads.
    for (first, second) in [
        ("t.g/upper.g.gate.1.escape", "t.g/lower.g.gate.1.via"),
        ("t.g/lower.g.gate.1.via", "t.g/upper.g.gate.1.escape"),
        ("t.g/lower.g.gate.1.escape", "t.g/upper.g.gate.1.via"),
    ] {
        let error = unproven(unseparated(first, second), vec![]);
        assert_eq!(
            apart_notes(&error, &expanded),
            ["g's joins."],
            "{first} and {second}"
        );
    }
    // A listed escape-to-via pair of the second wire's that the proof
    // marks a separation, behind the first's via-to-via: both, in the
    // expansion's order.
    let error = unproven(
        unseparated("t.g/upper.g.gate.1.via", "t.g/lower.g.gate.1.via"),
        vec![lack(
            "t.h/lower.h.gate.1.escape",
            "t.h/upper.h.gate.1.via",
            true,
        )],
    );
    assert_eq!(apart_notes(&error, &expanded), ["g's joins.", "h's joins."]);
    // Neither two shapes of one join, nor a listed pair that the proof
    // doesn't mark a separation, nor a pair on a layer that the record
    // doesn't hold.
    let error = unproven(
        unseparated("t.g/upper.g.gate.1.escape", "t.g/upper.g.gate.1.via"),
        vec![lack(
            "t.h/lower.h.gate.1.escape",
            "t.h/upper.h.gate.1.via",
            false,
        )],
    );
    assert!(apart_notes(&error, &expanded).is_empty());
    let mut on_m2 = unseparated("t.g/upper.g.gate.1.escape", "t.g/lower.g.gate.1.via");
    if let Lacking::Unseparated(u) = &mut on_m2 {
        u.second_layer = "m2".to_string();
    }
    assert!(apart_notes(&unproven(on_m2, vec![]), &expanded).is_empty());
}

/// A diagram of two frames, `a` and `b`, as `text` writes them: in `a`, a
/// track `t` whose wire stops at `n1`; in `b`, a thing `o1`; and a strap of
/// the layout's own that makes `strap.x/g`.
fn two_frames() -> (Expanded, String) {
    let text = "layout(\n    frames = [\n        frame(t := track(wire(\"x\", n1))),\n        \
                frame(\n            o1 := thing(),\n        ),\n    ],\n    straps = [\n        \
                strap(\"vss\", g1, g2),\n    ],\n)\n"
        .to_string();
    let at = |s: &str| text.find(s).expect("in the text") as u32;
    let origin = |name: &str, start: u32, end: u32| Origin {
        name: name.to_string(),
        start,
        end,
        what: format!("what makes {name}"),
        ..Default::default()
    };
    let frame_a = at("frame(t");
    let frame_b = at("frame(\n");
    let expanded = Expanded {
        provenance: vec![
            origin("n1", at("n1"), at("n1") + 2),
            origin("o1", at("o1 :="), at("o1 :=") + 13),
            origin("strap.x/g", at("strap("), at("strap(") + 20),
        ],
        frames: vec![
            FrameIndex {
                name: "a".into(),
                start: frame_a,
                end: frame_a + 33,
                tracks: vec![TrackIndex {
                    label: "t".into(),
                    wires: vec![WireIndex {
                        stops: vec!["n1".into()],
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
            FrameIndex {
                name: "b".into(),
                start: frame_b,
                end: at("        ),\n") + 9,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    (expanded, text)
}

/// A conflict that its narrowing stopped with 40 rows, more than its words
/// show: 25 of `n1`'s, 10 that name the strap, 4 of `o1`'s and one of frame
/// `b`'s offset alone; its narrowing kept both frames, each needed, and
/// the items that `items` says.
fn stopped(items: KeptParts) -> Failure {
    let mut rows = Vec::new();
    for k in 0..25 {
        rows.push(Row::new(&[("n1.x", 1)], k, None, "n1's row"));
    }
    for k in 0..10 {
        rows.push(Row {
            names: vec!["strap.x/g".into()],
            ..Row::new(&[("strap.x/g.y", 1)], k, None, "the strap's row")
        });
    }
    for k in 0..4 {
        rows.push(Row::new(&[("o1.y", 1)], k, None, "o1's row"));
    }
    rows.push(Row::new(&[("$frame.b", 1)], 0, None, "frame b's offset"));
    Failure::Constraint(ConstraintFailure {
        held: None,
        conflict: Some(Conflict {
            rows,
            grid: 5,
            factors: None,
            of: 99,
            stopped: "the solver stopped at its work limit".into(),
            off_grid: false,
            chooses: false,
            parts: vec![
                KeptParts {
                    kept: vec!["the frame `a`".into(), "the frame `b`".into()],
                    needed: true,
                },
                items,
            ],
            sites: None,
        }),
        reason: String::new(),
        lead: Lead::Conflict,
        notes: Vec::new(),
        orders: Vec::new(),
        crossings: None,
    })
}

#[test]
fn a_stopped_narrowing_says_its_rows_by_the_diagrams_frames_and_items() {
    // More rows than its words show: the frames that they are of, each
    // needed with the other, then the items by their rows, the most first,
    // each of its frame or of none, the entries by their places, the rows
    // of no item, and the places of the items that it names alone, not the
    // first 30 rows.
    let (expanded, text) = two_frames();
    let items = KeptParts {
        kept: vec![
            "the track `t`".into(),
            "the entry that makes o1".into(),
            "the entry that makes strap.x/g".into(),
        ],
        needed: false,
    };
    let said = located(
        &stopped(items),
        &expanded,
        text.as_bytes(),
        "b.stk",
        "diagram",
    )
    .expect("located");
    let expected = "\
contradictory geometry constraints: the solver stopped at its work limit while narrowing them \
down: these 40 of its 99 can't all hold, but not all of them may be needed.
They are of the diagram's frames `a` (25 rows) and `b` (5 rows), each needed with the other: \
without either, the rest of the rows hold.
By the 3 items of the diagram that they are of, the most rows first:
  the track `t` of the frame `a`: 25 rows
  the entry at b.stk:9:9, of no frame: 10 rows
  the entry at b.stk:5:13 of the frame `b`: 4 rows
And 1 row of no item of the diagram's, as the rows' and the frames' offsets.
Where the diagram writes them:
b.stk:3:36: n1: what makes n1";
    assert!(said.starts_with(expected), "{said}");
    assert!(!said.contains("n1's row"), "{said}");
    // Where the narrowing's items' level ended, the items that it found,
    // each needed with the others.
    let items = KeptParts {
        kept: vec!["the track `t`".into(), "the entry that makes o1".into()],
        needed: true,
    };
    let said = located(
        &stopped(items),
        &expanded,
        text.as_bytes(),
        "b.stk",
        "diagram",
    )
    .expect("located");
    assert!(
        said.contains(
            "Its narrowing found the 2 items of the diagram that they are of, each needed with \
             the other: without either, the rest of the rows hold. By their rows, the most \
             first:\n  the track `t` of the frame `a`: 25 rows\n  the entry at b.stk:5:13 of \
             the frame `b`: 4 rows\nAnd 1 row"
        ),
        "{said}"
    );
    // Where no trial ran, as where the metric's budget ran out before the
    // narrowing began, or the request gave no parts: its rows by the
    // drawing's parts all the same, each frame that they are of and the
    // items by their rows, none said to be needed (Sol's review of #301).
    let Failure::Constraint(mut error) = stopped(KeptParts::default()) else {
        unreachable!()
    };
    error.conflict.as_mut().expect("a conflict").parts.clear();
    let said = located(
        &Failure::Constraint(error),
        &expanded,
        text.as_bytes(),
        "b.stk",
        "diagram",
    )
    .expect("located");
    assert!(
        said.contains(
            "these 40 of its 99 can't all hold, but not all of them may be needed.\nThey are of \
             the diagram's frames `a` (25 rows) and `b` (5 rows).\nBy the 3 items of the \
             diagram that they are of, the most rows first:\n"
        ),
        "{said}"
    );
    assert!(!said.contains("n1's row"), "{said}");
    // A drawing of no items, as an expansion that places nothing: its first
    // rows, as before.
    let Failure::Constraint(error) = stopped(KeptParts::default()) else {
        unreachable!()
    };
    let said = located(
        &Failure::Constraint(error),
        &Expanded::default(),
        text.as_bytes(),
        "b.stk",
        "diagram",
    )
    .expect("located");
    assert!(said.contains("  and 10 more"), "{said}");
    assert!(said.contains("n1's row"), "{said}");
}

#[test]
fn a_stopped_narrowing_of_rows_of_no_placed_item_says_them_by_the_frames() {
    // 31 rows of frame `b`'s offset and of pads, no item's and so nothing
    // placed (Sol's review of #301): the frames that they are of and the
    // rows of no item, not the first 30 rows.
    let (expanded, text) = two_frames();
    let mut rows = Vec::new();
    for k in 0..20 {
        rows.push(Row::new(&[("$frame.b", 1)], k, None, "frame b's offset"));
    }
    for k in 0..11 {
        rows.push(Row::new(&[("$pad.q.m1.x0", 1)], k, None, "a pad"));
    }
    let failure = Failure::Constraint(ConstraintFailure {
        held: None,
        conflict: Some(Conflict {
            rows,
            grid: 5,
            factors: None,
            of: 99,
            stopped: "the metric solve's budget ran out".into(),
            off_grid: false,
            chooses: false,
            parts: Vec::new(),
            sites: None,
        }),
        reason: String::new(),
        lead: Lead::Conflict,
        notes: Vec::new(),
        orders: Vec::new(),
        crossings: None,
    });
    let said = located(&failure, &expanded, text.as_bytes(), "b.stk", "diagram").expect("located");
    assert_eq!(
        said,
        "contradictory geometry constraints: the metric solve's budget ran out while narrowing \
         them down: these 31 of its 99 can't all hold, but not all of them may be needed.\nThey \
         are of the diagram's frame `b` (20 rows).\nAnd 31 rows of no item of the diagram's, as \
         the rows' and the frames' offsets."
    );
}

#[test]
fn a_failure_that_names_a_rails_run_on_and_its_straps_landing_says_what_to_write() {
    // The expansion's record of a strap that lands on `g2`'s left end,
    // where `g2` is taken on to `v`, which the strap doesn't list
    // (`Expanded.run_on`; Sol's review of #301): a conflict whose rows
    // name `g2`'s metal taken on and the strap's landing on `g1` says its
    // words after its own; one that names one side alone doesn't.
    let text = "layout(\n    straps = [strap(\"vss\", g1, g2, layer = \"m3\")],\n)\n";
    let start = text.find("strap(").expect("the strap") as u32;
    let mut expanded = Expanded::default();
    for name in ["g2/left_end-v", "strap.vss.g1-g2/g1", "g2.left_end"] {
        expanded.provenance.push(Origin {
            name: name.to_string(),
            start,
            end: start + 36,
            what: format!("what makes {name}"),
            ..Default::default()
        });
    }
    expanded.run_on.push(RunOnUnder {
        rail_prefixes: vec!["g2/left_end-".into()],
        rail_names: vec!["v@g2".into()],
        strap_prefixes: vec![
            "strap.vss.g1-g2/".into(),
            "g1/".into(),
            "g1.".into(),
            "native.g1.".into(),
        ],
        strap_names: Vec::new(),
        words: "The strap strap.vss.g1-g2 lands on `g2`'s left end: write it so.".into(),
        ..Default::default()
    });
    let conflict = |rows: Vec<Row>| {
        Failure::Constraint(ConstraintFailure {
            held: None,
            conflict: Some(Conflict {
                rows,
                grid: 5,
                factors: None,
                of: 9,
                stopped: String::new(),
                off_grid: false,
                chooses: false,
                parts: Vec::new(),
                sites: None,
            }),
            reason: String::new(),
            lead: Lead::Conflict,
            notes: Vec::new(),
            orders: Vec::new(),
            crossings: None,
        })
    };
    let named = |name: &str, variable: &str, lower: i64| Row {
        names: vec![name.to_string()],
        ..Row::new(&[(variable, 1)], lower, None, name)
    };
    let both = conflict(vec![
        named("g2/left_end-v", "g2.left_end.x", 1),
        named("strap.vss.g1-g2/g1", "strap.vss.g1-g2/g1.x", 0),
    ]);
    let said = located(&both, &expanded, text.as_bytes(), "b.stk", "diagram").expect("located");
    assert!(
        said.contains("\nThe strap strap.vss.g1-g2 lands on `g2`'s left end: write it so.\n"),
        "{said}"
    );
    let one = conflict(vec![named("g2/left_end-v", "g2.left_end.x", 1)]);
    let said = located(&one, &expanded, text.as_bytes(), "b.stk", "diagram").expect("located");
    assert!(!said.contains("write it so"), "{said}");
}

#[test]
fn a_separation_that_a_column_on_the_strap_lacks_from_the_rails_column_says_what_to_write() {
    // Sol's re-review of #301 (sky130A): one rail `g` taken on to `v` on m2,
    // a strap on m3 from `g` to another column `u` on m2, held 400 nm from
    // `v` by `most_gap`: the proof lacks `v`'s landing on `g` apart from
    // `u`'s station on the strap, the columns' own stations, which the
    // record holds by name (`RunOnUnder.rail_names`, `strap_names`): the
    // words follow, either way round, and in a listed pair too; but not
    // after a pair of one side, nor after a pair of names that merely
    // begin with a station's.
    let expanded = Expanded {
        run_on: vec![RunOnUnder {
            rail_prefixes: vec!["g/left_end-".into()],
            rail_names: vec!["v@g".into()],
            strap_prefixes: vec!["strap.vss.u-g/".into()],
            strap_names: vec!["u@strap.vss.u-g".into()],
            words: "Move the join to the strap.".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let unproven = |lacking: Lacking, lacks: Vec<failures::Lack>| {
        Failure::Unproven(Unproven {
            lacking,
            lacks,
            others: 0,
            ruled_out: None,
        })
    };
    let said = |failure: &Failure| run_on_notes(failure, &expanded);
    for (first, second) in [("v@g", "u@strap.vss.u-g"), ("u@strap.vss.u-g", "v@g")] {
        assert_eq!(
            said(&unproven(unseparated(first, second), vec![])),
            ["Move the join to the strap."],
            "{first} and {second}"
        );
    }
    assert_eq!(
        said(&unproven(
            unseparated("x", "y"),
            vec![lack("g/left_end-v", "strap.vss.u-g/g", true)]
        )),
        ["Move the join to the strap."]
    );
    assert!(said(&unproven(unseparated("v@g", "g/left_end-v"), vec![])).is_empty());
    assert!(said(&unproven(unseparated("v@g2", "u@strap.vss.u-g"), vec![])).is_empty());
    // A pair is of the two sides or not: one of each across two pairs isn't.
    assert!(
        said(&unproven(
            unseparated("v@g", "x"),
            vec![lack("y", "u@strap.vss.u-g", true)]
        ))
        .is_empty()
    );
}

/// A conflict of one row, `reason`, of `x` at least 2 grid steps.
fn one_row(reason: &str) -> Conflict {
    Conflict {
        rows: vec![Row::new(&[("x.y", 1)], 2, None, reason)],
        grid: 5,
        factors: None,
        of: 4,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
        parts: Vec::new(),
        sites: None,
    }
}

#[test]
fn a_conflict_of_one_sites_alternatives_says_why_each_fails() {
    // Each alternative after the conflict's rows: ruled out before the
    // solve with why, or by its own conflict, said as a conflict is, a line
    // further in; and with no site, the conflict's words are as they were.
    let plain = one_row("the joint row");
    let said = describe(&plain, None, "contradictory");
    assert_eq!(
        said,
        "contradictory: this one can't hold:\n  the joint row: x.y >= 0.01 um"
    );
    let with = Conflict {
        sites: Some(Box::new(SiteConflict {
            site: "s".into(),
            sites: vec!["s".into()],
            alternatives: vec![
                conflicts::AlternativeConflict {
                    alternative: "aligned".into(),
                    excluded: "its windows don't overlap".into(),
                    conflict: None,
                },
                conflicts::AlternativeConflict {
                    alternative: "two_vias".into(),
                    excluded: String::new(),
                    conflict: Some(one_row("m1 pads apart")),
                },
            ],
        })),
        ..plain
    };
    assert_eq!(
        describe(&with, None, "contradictory"),
        format!(
            "{said}\nSite s can't take any of its alternatives alone:\n  aligned: ruled out \
             before the solve: its windows don't overlap\n  two_vias: its constraints: this one \
             can't hold:\n    m1 pads apart: x.y >= 0.01 um"
        )
    );
}

#[test]
fn a_conflict_of_sites_together_names_them() {
    let joint = Conflict {
        sites: Some(Box::new(SiteConflict {
            site: String::new(),
            sites: vec!["a".into(), "b".into(), "c".into()],
            alternatives: Vec::new(),
        })),
        ..one_row("r")
    };
    assert!(
        describe(&joint, None, "contradictory")
            .ends_with("\nThey rule out the alternatives of sites a, b and c together."),
    );
    let one = Conflict {
        sites: Some(Box::new(SiteConflict {
            site: String::new(),
            sites: vec!["a".into()],
            alternatives: Vec::new(),
        })),
        ..one_row("r")
    };
    assert!(
        describe(&one, None, "contradictory")
            .ends_with("\nThey rule out the alternatives of site a together."),
    );
}
