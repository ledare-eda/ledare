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

/// An order that has its items meet says so along its axis, not that one
/// stands beside the other.
#[test]
fn an_order_that_has_its_items_meet_says_so() {
    use graph_rust_proto::ledare::routing::spatial_order::Direction;

    let said = |direction: Direction, meets: bool| {
        let order = SpatialOrder {
            direction: direction.into(),
            items: vec!["pad".into(), "strap".into()],
            layers: vec!["m1".into()],
            meets,
            ..Default::default()
        };
        order_relation(&order, None)
    };
    assert_eq!(
        said(Direction::LEFT_TO_RIGHT, true),
        "pad and strap sharing a width along x on m1"
    );
    assert_eq!(
        said(Direction::BOTTOM_TO_TOP, true),
        "pad and strap sharing a width along y on m1"
    );
    assert_eq!(
        said(Direction::BOTTOM_TO_TOP, false),
        "pad below strap on m1"
    );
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
             labelled."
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

/// A diagram of two frames, `a` and `b`, as `text` writes them: in `a`, a
/// track `t` whose wire stops at `n1`; in `b`, a thing `o1`; and a strap of
/// the layout's own that makes `strap.x/g`.
fn two_frames() -> (Expanded, String) {
    let text =
        "layout(\n    frames = [\n        frame(t := track(wire(net(\"x\"), n1))),\n        \
                frame(\n            o1 := thing(),\n        ),\n    ],\n    straps = [\n        \
                strap(net(\"vss\"), g1, g2),\n    ],\n)\n"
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
b.stk:3:41: n1: what makes n1";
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

#[test]
fn located_cites_pinned_row_and_frame_gap_statements_and_quotes_them() {
    use placement_rust_proto::ledare::rows::{
        DeclaredFrame, Diodes, Transistors, Value, declared_row, stated_gap, value,
    };

    let text = concat!(
        "layout(\n",
        "    rows = [\n",
        "        pp_n := row(\"M1\"),\n",
        "        kp_n := diode(\"D1\"),\n",
        "    ],\n",
        "    statements = [\n",
        "        exact_gap(pp_n, kp_n, 5000),\n",
        "        exact_gap(left, right, 1000),\n",
        "    ],\n",
        ")\n",
    );
    let declared = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pp_n".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Diodes(Box::new(Diodes {
                        name: Some(Value {
                            value: Some(value::Value::Str("kp_n".into())),
                            ..Default::default()
                        })
                        .into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            gaps: vec![StatedGap {
                gap: Some(stated_gap::Gap::Nm(5000)),
                source: "layout.stk:7".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Conflict containing ONLY a pinned row gap (no expanded provenance names):
    // still cites exact_gap(...) on the conflict line and under Where the
    // diagram writes them, even with no room found.
    let mut row = Row::new(
        &[("$row.kp_n", 1), ("$row.pp_n", -1)],
        -1329,
        None,
        "pp_n above kp_n as placed (5000 nm), pinned",
    );
    row.source = conflicts::row_gap_source("", "pp_n", "kp_n");
    let conflict = Conflict {
        rows: vec![row],
        grid: 5,
        factors: None,
        of: 1,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
        parts: Vec::new(),
        sites: None,
    };
    let failure = Failure::Constraint(ConstraintFailure {
        held: None,
        conflict: Some(conflict),
        reason: String::new(),
        lead: Lead::Conflict,
        notes: Vec::new(),
        orders: Vec::new(),
        crossings: None,
    });
    let said = located_with(
        &failure,
        &Expanded::default(),
        text.as_bytes(),
        "layout.stk",
        "diagram",
        Some(&declared),
        None,
    )
    .expect("located");
    assert!(
        said.contains(
            "  pp_n above kp_n as placed (5000 nm), pinned by exact_gap(pp_n, kp_n, 5000) \
             (layout.stk:7:9): $row.kp_n >= $row.pp_n - 6.645 um"
        ),
        "{said}"
    );
    assert!(
        said.contains(concat!(
            "Where the diagram writes them:\n",
            "layout.stk:7:9: exact_gap(pp_n, kp_n, 5000): the pinned gap between `pp_n` and `kp_n`\n",
            "        exact_gap(pp_n, kp_n, 5000),\n",
            "        ^^^^^^^^^^^^^^^^^^^^^^^^^^^",
        )),
        "{said}"
    );

    // Cross-file gap statement: cited on the conflict line via `at other.stk:7`,
    // without an empty `Where the diagram writes them:` section.
    let mut cross_file = declared.clone();
    cross_file.frames[0].gaps[0].source = "other.stk:7".into();
    let said = located_with(
        &failure,
        &Expanded::default(),
        text.as_bytes(),
        "layout.stk",
        "diagram",
        Some(&cross_file),
        None,
    )
    .expect("located");
    assert!(
        said.contains(
            "  pp_n above kp_n as placed (5000 nm), pinned at other.stk:7: \
             $row.kp_n >= $row.pp_n - 6.645 um"
        ),
        "{said}"
    );
    assert!(!said.contains("Where the diagram writes them:"), "{said}");

    // Pinned frame gap carrying `$gap.frame:...` in `row.names` and a reason not
    // ending in `, pinned`: appends `, pinned by ...` and quotes the statement.
    let framed = Declarations {
        frames: vec![
            DeclaredFrame {
                name: "left".into(),
                ..Default::default()
            },
            DeclaredFrame {
                name: "right".into(),
                ..Default::default()
            },
        ],
        gaps: vec![StatedGap {
            gap: Some(stated_gap::Gap::Nm(1000)),
            source: "layout.stk:8".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut frow = Row::new(
        &[("$frame.left", 1), ("$frame.right", -1)],
        -200,
        None,
        "frame right as stated (1000 nm) from frame left, or as the rules between their shapes ask",
    );
    frow.names
        .push(conflicts::frame_gap_source("left", "right"));
    let frame_failure = Failure::Constraint(ConstraintFailure {
        held: None,
        conflict: Some(Conflict {
            rows: vec![frow],
            grid: 5,
            factors: None,
            of: 1,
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
    });
    let said = located_with(
        &frame_failure,
        &Expanded::default(),
        text.as_bytes(),
        "layout.stk",
        "diagram",
        Some(&framed),
        None,
    )
    .expect("located");
    assert!(
        said.contains(
            "frame right as stated (1000 nm) from frame left, or as the rules between their \
             shapes ask, pinned by exact_gap(left, right, 1000) (layout.stk:8:9):"
        ),
        "{said}"
    );
    assert!(
        said.contains(
            "layout.stk:8:9: exact_gap(left, right, 1000): the pinned gap between frames `left` \
             and `right`"
        ),
        "{said}"
    );
}

#[test]
fn multi_call_gap_line_disambiguates_or_falls_back_to_file_line() {
    use placement_rust_proto::ledare::rows::{
        DeclaredFrame, Transistors, declared_row, stated_gap,
    };

    let row_decl = |name: &str| DeclaredRow {
        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
            name: name.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let text = concat!(
        "layout(\n",
        "    statements = [exact_gap(a, b, 100), exact_gap(b, c, 200, why = \"match a\")],\n",
        "    extra = [\n",
        "        abut(\"left\"), exact_gap(c, d, 300),\n",
        "        exact_gap(d, e, 400), exact_gap(d, e, 450),\n",
        "    ],\n",
        ")\n",
    );
    let declared = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![
                row_decl("a"),
                row_decl("b"),
                row_decl("c"),
                row_decl("d"),
                row_decl("e"),
            ],
            gaps: vec![
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(100)),
                    source: "layout.stk:2".into(),
                    ..Default::default()
                },
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(200)),
                    source: "layout.stk:2".into(),
                    ..Default::default()
                },
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(300)),
                    source: "layout.stk:4".into(),
                    ..Default::default()
                },
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(400)),
                    source: "layout.stk:5".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let fail_for = |upper: &str, lower: &str, nm: i64| {
        let mut row = Row::new(
            &[
                (format!("$row.{lower}").as_str(), 1),
                (format!("$row.{upper}").as_str(), -1),
            ],
            -nm / 5,
            None,
            &format!("{upper} above {lower} as placed ({nm} nm), pinned"),
        );
        row.source = conflicts::row_gap_source("", upper, lower);
        Failure::Constraint(ConstraintFailure {
            held: None,
            conflict: Some(Conflict {
                rows: vec![row],
                grid: 5,
                factors: None,
                of: 1,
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

    // Inline `statements = [exact_gap(a, b, 100), exact_gap(b, c, 200, why = "match a")]`:
    // `(a, b)` cites `exact_gap(a, b, 100)` at column 19 (ignoring `statements = [` and `why = "match a"`).
    let ab = located_with(
        &fail_for("a", "b", 100),
        &Expanded::default(),
        text.as_bytes(),
        "layout.stk",
        "diagram",
        Some(&declared),
        None,
    )
    .expect("located");
    assert!(
        ab.contains("pinned by exact_gap(a, b, 100) (layout.stk:2:19):"),
        "{ab}"
    );
    assert!(
        ab.contains("layout.stk:2:19: exact_gap(a, b, 100): the pinned gap between `a` and `b`"),
        "{ab}"
    );
    assert!(
        !ab.contains("exact_gap(b, c, 200, why = \"match a\"):"),
        "{ab}"
    );

    // Second exact_gap on line 2 cites exact_gap(b, c, 200, why = "match a") at column 41.
    let bc = located_with(
        &fail_for("b", "c", 200),
        &Expanded::default(),
        text.as_bytes(),
        "layout.stk",
        "diagram",
        Some(&declared),
        None,
    )
    .expect("located");
    assert!(
        bc.contains("pinned by exact_gap(b, c, 200, why = \"match a\") (layout.stk:2:41):"),
        "{bc}"
    );
    assert!(
        bc.contains(
            "layout.stk:2:41: exact_gap(b, c, 200, why = \"match a\"): the pinned gap between \
             `b` and `c`"
        ),
        "{bc}"
    );
    assert!(!bc.contains("exact_gap(a, b, 100):"), "{bc}");

    // Preceding abut("left") on line 4 does not hide exact_gap(c, d, 300).
    let cd = located_with(
        &fail_for("c", "d", 300),
        &Expanded::default(),
        text.as_bytes(),
        "layout.stk",
        "diagram",
        Some(&declared),
        None,
    )
    .expect("located");
    assert!(
        cd.contains("pinned by exact_gap(c, d, 300) (layout.stk:4:23):"),
        "{cd}"
    );

    // Ambiguous duplicate exact_gap(d, e, ...) on line 5 falls back to `at layout.stk:5`.
    let de = located_with(
        &fail_for("d", "e", 400),
        &Expanded::default(),
        text.as_bytes(),
        "layout.stk",
        "diagram",
        Some(&declared),
        None,
    )
    .expect("located");
    assert!(de.contains("pinned at layout.stk:5:"), "{de}");
    assert!(!de.contains("Where the diagram writes them:"), "{de}");

    // `room_words` also disambiguates line 2 to exact_gap(b, c, 200, why = "match a") at col 41.
    let room = Room {
        gaps: Some(vec![
            results::RowGap {
                upper: "a".into(),
                lower: "b".into(),
                placed: 100,
                least: 100,
                free: false,
                frame: String::new(),
            },
            results::RowGap {
                upper: "b".into(),
                lower: "c".into(),
                placed: 200,
                least: 500,
                free: false,
                frame: String::new(),
            },
        ]),
        of: String::new(),
        conflict: None,
        frames: Vec::new(),
        framed: false,
        undetermined: None,
    };
    let words = room_words(
        &room,
        &declared,
        &Source::new(text.as_bytes()),
        "layout.stk",
        "diagram",
    )
    .expect("room_words")
    .expect("pinned widening");
    assert!(
        words.contains(
            "layout.stk:2:41: exact_gap(b, c, 200, why = \"match a\"): 500 nm at the least \
             (placed 200)"
        ),
        "{words}"
    );
}

#[test]
fn stopped_conflict_retains_sourced_pinned_gap_provenance() {
    use placement_rust_proto::ledare::rows::{
        DeclaredFrame, Transistors, declared_row, stated_gap,
    };

    let (expanded, mut text) = two_frames();
    text.push_str("        exact_gap(r1, r2, 500),\n");
    let gap_line = text.lines().count();
    let declared = Declarations {
        frames: vec![DeclaredFrame {
            name: "a".into(),
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "r1".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "r2".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            gaps: vec![StatedGap {
                gap: Some(stated_gap::Gap::Nm(500)),
                source: format!("b.stk:{gap_line}"),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let Failure::Constraint(mut error) = stopped(KeptParts {
        kept: vec!["the track `t`".into()],
        needed: false,
    }) else {
        unreachable!()
    };
    let mut gap_row = Row::new(
        &[("$row.r2", 1), ("$row.r1", -1)],
        -100,
        None,
        "r1 above r2 as placed (500 nm), pinned",
    );
    gap_row.source = conflicts::row_gap_source("a", "r1", "r2");
    error
        .conflict
        .as_mut()
        .expect("conflict")
        .rows
        .push(gap_row);

    let said = located_with(
        &Failure::Constraint(error.clone()),
        &expanded,
        text.as_bytes(),
        "b.stk",
        "diagram",
        Some(&declared),
        None,
    )
    .expect("located");
    assert!(
        said.contains(&format!(
            "Among them, 1 pinned gap statement (it may not be needed): \
             exact_gap(r1, r2, 500) (b.stk:{gap_line}:9)."
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "b.stk:{gap_line}:9: exact_gap(r1, r2, 500): the pinned gap between `r1` and `r2` \
             of frame `a`"
        )),
        "{said}"
    );

    // Cross-file gap with no placed drawing items still reports the gap in the tally
    // without an empty `Where the diagram writes them:` section.
    let mut no_places = expanded.clone();
    no_places.provenance.clear();
    let mut cross = declared.clone();
    cross.frames[0].gaps[0].source = "other.stk:9".into();
    let said = located_with(
        &Failure::Constraint(error),
        &no_places,
        text.as_bytes(),
        "b.stk",
        "diagram",
        Some(&cross),
        None,
    )
    .expect("located");
    assert!(
        said.contains(
            "Among them, 1 pinned gap statement (it may not be needed): \
             the pinned gap between `r1` and `r2` of frame `a` at other.stk:9."
        ),
        "{said}"
    );
    assert!(!said.contains("Where the diagram writes them:"), "{said}");
}

#[test]
fn room_describe_distinguishes_infeasible_from_already_holding() {
    let holding = Room {
        gaps: Some(vec![results::RowGap {
            upper: "a".into(),
            lower: "b".into(),
            placed: 5000,
            least: 5000,
            free: false,
            frame: String::new(),
        }]),
        of: String::new(),
        conflict: None,
        frames: Vec::new(),
        framed: false,
        undetermined: None,
    };
    assert_eq!(
        room_describe(&holding, None),
        "More room between the rows may still help, but the room's solve already holds at the \
         gaps as placed, so no least widening was found."
    );
    let framed_holding = Room {
        framed: true,
        frames: vec![results::FrameGap {
            left: "l".into(),
            right: "r".into(),
            placed: 1000,
            least: 1000,
            free: false,
        }],
        ..holding
    };
    assert_eq!(
        room_describe(&framed_holding, None),
        "More room between the rows and the frames may still help, but the room's solve already \
         holds at the gaps as placed, so no least widening was found."
    );
    let infeasible = Room {
        gaps: None,
        of: String::new(),
        conflict: None,
        frames: Vec::new(),
        framed: false,
        undetermined: None,
    };
    assert_eq!(
        room_describe(&infeasible, None),
        "More room between the rows wouldn't let them all hold."
    );
}

#[test]
fn located_formats_unanchored_box_dependent_unproven_and_work_limit() {
    let text = "wire(net(\"x\"), a, b)\n";
    let expanded = Expanded {
        provenance: vec![
            Origin {
                name: "a".into(),
                start: 10,
                end: 11,
                what: "the first node".into(),
                ..Default::default()
            },
            Origin {
                name: "b".into(),
                start: 13,
                end: 14,
                what: "the second node".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let unanchored = located(
        &Failure::Unanchored(vec!["a.x".into()]),
        &expanded,
        text.as_bytes(),
        "f.stk",
        "diagram",
    )
    .expect("unanchored");
    assert!(unanchored.contains("[a.x (f.stk:1:11)]"), "{unanchored}");
    assert!(
        unanchored.contains("f.stk:1:11: a: the first node"),
        "{unanchored}"
    );

    let boxed = located(
        &Failure::BoxDependent(vec!["b.y".into()]),
        &expanded,
        text.as_bytes(),
        "f.stk",
        "diagram",
    )
    .expect("box dependent");
    assert!(boxed.contains("[b.y (f.stk:1:14)]"), "{boxed}");
    assert!(boxed.contains("f.stk:1:14: b: the second node"), "{boxed}");

    let limited = located(
        &Failure::WorkLimit {
            pass: Pass::Decide,
            limited: Limited {
                what: "the wire length".into(),
                limit: Limit::Work(10.0),
                spent: Vec::new(),
            },
            open: Some(OpenChoices {
                pairs: vec![OpenPair {
                    items: vec!["a".into(), "b".into()],
                    relations: 1,
                }],
                rooms: vec!["a".into()],
                row_gaps: 1,
                ..Default::default()
            }),
        },
        &expanded,
        text.as_bytes(),
        "f.stk",
        "diagram",
    )
    .expect("work limit");
    assert!(
        limited.contains("a (f.stk:1:11) and b (f.stk:1:14)"),
        "{limited}"
    );
    assert!(
        limited.contains("bazel build :<block>_<pdk>_choices"),
        "{limited}"
    );
    assert!(
        limited.contains("Where the diagram writes them:"),
        "{limited}"
    );
}

#[test]
fn facing_unpaired_note_distinguishes_column_placement_and_skips_scripts() {
    use expansion_rust_proto::ledare::stick::ColumnIndex;
    use failures::Unseparated;
    use graph_rust_proto::ledare::routing::{
        Graph, Landing, Node, Pin, Segment, Via, node, segment,
    };

    let pin_node = |name: &str| Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: name.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let via_node = |name: &str, on: Option<(&str, &str)>| {
        let mut via = Via {
            name: name.into(),
            bottom: "m1".into(),
            top: "m2".into(),
            ..Default::default()
        };
        if let Some((a, b)) = on {
            *via.on.get_or_insert_default() = Landing {
                first: a.into(),
                second: b.into(),
                ..Default::default()
            };
        }
        Node {
            kind: Some(node::Kind::Via(Box::new(via))),
            ..Default::default()
        }
    };
    let seg = |name: &str, start: &str, end: &str, dir: segment::Direction| Segment {
        name: name.into(),
        layer: "m1".into(),
        start: start.into(),
        end: end.into(),
        direction: dir.into(),
        ..Default::default()
    };

    let base_graph = |extra_nodes: Vec<Node>| Graph {
        nodes: [
            vec![
                pin_node("pu"),
                pin_node("pl"),
                via_node("vu", None),
                via_node("vl", None),
            ],
            extra_nodes,
        ]
        .concat(),
        segments: vec![
            seg("eu", "pu", "vu", segment::Direction::DOWN),
            seg("el", "pl", "vl", segment::Direction::UP),
        ],
        ..Default::default()
    };
    let failure = Failure::Unproven(Unproven {
        lacking: Lacking::Unseparated(Unseparated {
            first: "eu".into(),
            first_layer: "m1".into(),
            first_net: "evb".into(),
            second: "el".into(),
            second_layer: "m1".into(),
            second_net: "evb".into(),
            by: By::None,
            gap: 0,
            statement: String::new(),
            one_net: true,
        }),
        lacks: Vec::new(),
        others: 0,
        ruled_out: None,
    });
    let frame_with = |stops: Vec<&str>, col_nodes: Vec<&str>| FrameIndex {
        tracks: vec![TrackIndex {
            label: "t3".into(),
            wires: vec![WireIndex {
                name: "t3.evb".into(),
                net: "evb".into(),
                layer: "m2".into(),
                stops: stops.into_iter().map(String::from).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        columns: if col_nodes.is_empty() {
            Vec::new()
        } else {
            vec![ColumnIndex {
                label: "c_evb".into(),
                net: "evb".into(),
                layer: "m3".into(),
                nodes: col_nodes.into_iter().map(String::from).collect(),
                ..Default::default()
            }]
        },
        ..Default::default()
    };
    let expanded_with = |graph: Graph, frame: FrameIndex| {
        let mut expanded = Expanded {
            frames: vec![frame],
            ..Default::default()
        };
        *expanded.graph.get_or_insert_default() = graph;
        expanded
    };

    // 1. Column written between the two facing vias.
    let between = expanded_with(
        base_graph(vec![via_node("c@t3", None)]),
        frame_with(vec!["vu", "c@t3", "vl"], vec!["c@t3"]),
    );
    let said = located(&failure, &between, b"", "f.stk", "diagram").expect("located");
    assert!(
        said.contains(
            "These two joins face each other on the wire of \"evb\" on `t3`, with `c_evb` written between them"
        ),
        "{said}"
    );

    // 2. Column landing over only one of the two facing vias (in an `among`
    // with one, or narrowed by `centred_on`).
    let split = expanded_with(
        base_graph(vec![via_node("c@t3", Some(("vu", "vu")))]),
        frame_with(vec!["vu", "vl"], vec!["c@t3"]),
    );
    let said = located(&failure, &split, b"", "f.stk", "diagram").expect("located");
    assert!(
        said.contains(
            "These two joins face each other on the wire of \"evb\" on `t3`, while `c_evb` lands over only one of them"
        ),
        "{said}"
    );

    // 3. Column rising directly from one of the vias (`centred_on`).
    let on_via = expanded_with(base_graph(vec![]), frame_with(vec!["vu", "vl"], vec!["vu"]));
    let said = located(&failure, &on_via, b"", "f.stk", "diagram").expect("located");
    assert!(
        said.contains(
            "These two joins face each other on the wire of \"evb\" on `t3`, with `c_evb` rising directly from one of them"
        ),
        "{said}"
    );

    // 4. General unpaired facing escapes on the same wire.
    let general = expanded_with(base_graph(vec![]), frame_with(vec!["vu", "vl"], vec![]));
    let said = located(&failure, &general, b"", "f.stk", "diagram").expect("located");
    assert!(
        said.contains(
            "These two joins face each other on the wire of \"evb\" on `t3`, but each took a via of its own instead of sharing a construction"
        ),
        "{said}"
    );

    // 5. Procedural scripts (`writer == "script"`) emit no Stick-specific note.
    let script_said = located(&failure, &between, b"", "f.py", "script").expect("located");
    assert!(
        !script_said.contains("These two joins face each other"),
        "{script_said}"
    );

    // 6. Vias with no vertical escape segments on the lacking layer (e.g. two
    // column vias failing on via2) must not panic and emit no facing note.
    let col_failure = Failure::Unproven(Unproven {
        lacking: Lacking::Unseparated(Unseparated {
            first: "c@t3".into(),
            first_layer: "via2".into(),
            first_net: "evb".into(),
            second: "c2@t3".into(),
            second_layer: "via2".into(),
            second_net: "evb".into(),
            by: By::None,
            gap: 0,
            statement: String::new(),
            one_net: true,
        }),
        lacks: Vec::new(),
        others: 0,
        ruled_out: None,
    });
    let two_cols = expanded_with(
        base_graph(vec![via_node("c@t3", None), via_node("c2@t3", None)]),
        frame_with(vec!["c@t3", "c2@t3"], vec!["c@t3", "c2@t3"]),
    );
    let col_said = located(&col_failure, &two_cols, b"", "f.stk", "diagram").expect("located");
    assert!(
        !col_said.contains("These two joins face each other"),
        "{col_said}"
    );

    // 7. Two facing m1->m2 vias failing on their cut layer (`via1`) still
    // resolve through their incoming vertical escapes on `via.bottom` (`m1`)
    // and emit the facing-joins note.
    let cut_failure = Failure::Unproven(Unproven {
        lacking: Lacking::Unseparated(Unseparated {
            first: "vu".into(),
            first_layer: "via1".into(),
            first_net: "evb".into(),
            second: "vl".into(),
            second_layer: "via1".into(),
            second_net: "evb".into(),
            by: By::None,
            gap: 0,
            statement: String::new(),
            one_net: true,
        }),
        lacks: Vec::new(),
        others: 0,
        ruled_out: None,
    });
    let cut_said = located(&cut_failure, &between, b"", "f.stk", "diagram").expect("located");
    assert!(
        cut_said.contains(
            "These two joins face each other on the wire of \"evb\" on `t3`, with `c_evb` written between them"
        ),
        "{cut_said}"
    );

    // 8. A column rising directly (`centred_on`) from an intermediate contact via
    // between `vu` and `vl` has an incoming pin escape and must not be
    // misreported as a column written between them.
    let mut over_mid_graph = base_graph(vec![pin_node("pm"), via_node("vm", None)]);
    over_mid_graph
        .segments
        .push(seg("em", "pm", "vm", segment::Direction::DOWN));
    let over_mid = expanded_with(
        over_mid_graph,
        frame_with(vec!["vu", "vm", "vl"], vec!["vm"]),
    );
    let over_mid_said = located(&failure, &over_mid, b"", "f.stk", "diagram").expect("located");
    assert!(
        !over_mid_said.contains("written between them"),
        "{over_mid_said}"
    );
    assert!(
        over_mid_said.contains("but each took a via of its own instead of sharing a construction"),
        "{over_mid_said}"
    );
}

/// A script's child `half` in the row `core`, its pins `d` and `e` each landed
/// by a via and run up on m4, and the conflict of the two runs, 1000 nm apart
/// at most by the pins' windows where 1300 are asked, on the 5 nm grid.
struct NearPins {
    conflict: Conflict,
    expanded: Expanded,
    declared: Declarations,
}

impl NearPins {
    fn new() -> NearPins {
        use graph_rust_proto::ledare::routing::{Graph, Node, Pin, Segment};
        use placement_rust_proto::ledare::rows::{
            DeclaredFrame, Instances, Value, value::Value as V,
        };
        let pin = |net: &str| Node {
            kind: Some(node::Kind::Pin(Box::new(Pin {
                name: format!("p_{net}"),
                source: format!("core.half.{net}"),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let run = |net: &str| Segment {
            name: format!("{net}_run"),
            layer: "m4".into(),
            start: format!("{net}_land"),
            end: format!("{net}_edge"),
            direction: segment::Direction::UP.into(),
            ..Default::default()
        };
        let mut expanded = Expanded::default();
        *expanded.graph.get_or_insert_default() = Graph {
            nodes: vec![pin("d"), pin("e")],
            segments: vec![run("d"), run("e")],
            ..Default::default()
        };
        let mut cells = Instances {
            left: vec!["half".into()],
            ..Default::default()
        };
        *cells.name.get_or_insert_default() = Value {
            value: Some(V::Str("core".into())),
            ..Default::default()
        };
        let declared = Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![DeclaredRow {
                    row: Some(declared_row::Row::Instances(Box::new(cells))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut order = Row::new(&[("e_land.x", 1), ("d_land.x", -1)], 260, None, "order");
        order.names = vec!["d_run".into(), "e_run".into()];
        let rows = vec![
            Row::new(&[("p_d.x", 1), ("$frame.f", -1)], -40, None, "window"),
            Row::new(&[("d_land.x", 1), ("p_d.x", -1)], 0, Some(0), "at"),
            order,
            Row::new(&[("e_land.x", 1), ("p_e.x", -1)], 0, Some(0), "at"),
            Row::new(&[("$frame.f", 1), ("p_e.x", -1)], -160, None, "window"),
        ];
        let conflict = Conflict {
            of: rows.len() as i64,
            rows,
            grid: 5,
            factors: Some([1, 1, 1, -1, 1].map(BigInt::from).to_vec()),
            stopped: String::new(),
            off_grid: false,
            chooses: false,
            parts: Vec::new(),
            sites: None,
        };
        NearPins {
            conflict,
            expanded,
            declared,
        }
    }

    fn note(&self, writer: &str) -> Option<String> {
        near_child_pins_note(&self.conflict, &self.expanded, &self.declared, writer)
    }

    /// The case with one change, which its note must not survive.
    fn silent(why: &str, change: impl FnOnce(&mut NearPins)) {
        let mut case = NearPins::new();
        change(&mut case);
        assert_eq!(case.note("script"), None, "{why}");
    }
}

#[test]
fn two_pins_of_one_child_too_near_for_straight_runs_say_what_to_do() {
    let case = NearPins::new();
    let script = case.note("script").expect("a note");
    assert!(
        script.starts_with(
            "The placed cell `half` lets its pins `d` and `e` stand at most 1 um apart across, \
             and a straight run on m4 at each, with its landing, needs 1.3 um. Moving the pins "
        ),
        "{script}"
    );
    assert!(script.contains("procedural_layouts.md"), "{script}");
    let diagram = case.note("diagram").expect("a note");
    assert!(diagram.contains("stick_format.md"), "{diagram}");
    // A row that the sum takes by its upper bound says the same.
    let mut turned = NearPins::new();
    let order = &mut turned.conflict.rows[2];
    order.terms = vec![("d_land.x".into(), 1), ("e_land.x".into(), -1)];
    (order.lower, order.upper) = (-1000, Some(-260));
    turned.conflict.factors.as_mut().expect("factors")[2] = BigInt::from(-1);
    assert_eq!(turned.note("script"), Some(script.clone()));
    // An order that the room of a landing's end pad sets says what releases it.
    let mut room = NearPins::new();
    room.conflict.rows[2].reason = format!("order{}d_land's end pad", conflicts::END_ROOM);
    let said = room.note("script").expect("a note");
    assert!(
        said.contains(
            "with its landing and the room of an end pad, which the no_end_pads statement named \
             above would release, needs 1.3 um."
        ) && said.ends_with(
            "which helps where that pin's landing, with that room, clears the other run."
        ),
        "{said}"
    );
    // It follows the failure's own notes.
    let failure = Failure::Constraint(ConstraintFailure {
        held: None,
        conflict: Some(case.conflict.clone()),
        reason: String::new(),
        lead: Lead::Conflict,
        notes: vec!["its own".into()],
        orders: Vec::new(),
        crossings: None,
    });
    let Some(Failure::Constraint(noted)) =
        with_near_child_pins(&failure, &case.expanded, &case.declared, "script")
    else {
        panic!("a noted conflict");
    };
    assert_eq!(noted.notes, vec!["its own".to_string(), script]);
}

#[test]
fn a_conflict_of_anything_else_has_no_note_of_near_pins() {
    NearPins::silent("narrowing stopped", |c| c.conflict.stopped = "limit".into());
    NearPins::silent("binaries among its rows", |c| c.conflict.chooses = true);
    NearPins::silent("no sum", |c| c.conflict.factors = None);
    NearPins::silent("a row counted twice", |c| {
        c.conflict.factors.as_mut().expect("factors")[1] = BigInt::from(2);
    });
    NearPins::silent("a second distance", |c| {
        let least = Row::new(&[("d_land.x", 1), ("p_d.x", -1)], 1, None, "length");
        c.conflict.rows[1] = least;
    });
    NearPins::silent("across y", |c| {
        c.conflict.rows[0].terms[0].0 = "p_d.y".into();
    });
    // The pins stand the other way round from the order.
    NearPins::silent("ordered wrongly", |c| c.conflict.rows[4].lower = 60);
    // Its order holds the landings alone, or runs of two layers, or across.
    NearPins::silent("landings alone", |c| {
        c.conflict.rows[2].names = vec!["d_land".into(), "e_land".into()];
    });
    NearPins::silent("two layers", |c| {
        c.expanded.graph.get_or_insert_default().segments[1].layer = "m5".into();
    });
    NearPins::silent("a run across", |c| {
        c.expanded.graph.get_or_insert_default().segments[0].direction =
            segment::Direction::LEFT.into();
    });
    // Pins of two children, whose places the parent's row sets, or of a
    // row that holds no children.
    NearPins::silent("two children", |c| {
        let Some(declared_row::Row::Instances(cells)) = &mut c.declared.frames[0].rows[0].row
        else {
            panic!("a row of cells");
        };
        cells.left.push("other".into());
        let graph = c.expanded.graph.get_or_insert_default();
        let Some(node::Kind::Pin(pin)) = &mut graph.nodes[1].kind else {
            panic!("a pin");
        };
        pin.source = "core.other.e".into();
    });
    NearPins::silent("no row of cells", |c| c.declared.frames[0].rows.clear());
}

/// A diode's two forms name each other (`diode_note`): a contact's via beside
/// the row's gate strap of its net, which wires on tracks join, names the
/// strap; the strap beside another net's gate strap names the wires; and
/// neither is said of another pair or to a script.
#[test]
fn diode_note_names_the_diodes_other_form() {
    use failures::Unseparated;
    use graph_rust_proto::ledare::routing::{Graph, Junction, Node, Pin, Segment, Via, node};
    use graph_rust_proto::ledare::routing::{segment, segment::Direction};

    let node = |kind| Node {
        kind: Some(kind),
        ..Default::default()
    };
    let pin = |name: &str| {
        node(node::Kind::Pin(Box::new(Pin {
            name: name.into(),
            source: format!("of.{name}"),
            ..Default::default()
        })))
    };
    let via = |name: &str| {
        node(node::Kind::Via(Box::new(Via {
            name: name.into(),
            bottom: "m1".into(),
            top: "m2".into(),
            ..Default::default()
        })))
    };
    let junction = |name: &str| {
        node(node::Kind::Junction(Box::new(Junction {
            name: name.into(),
            layer: "m1".into(),
            ..Default::default()
        })))
    };
    let piece = |name: &str, start: &str, end: &str, direction: segment::Direction| Segment {
        name: name.into(),
        layer: "m1".into(),
        start: start.into(),
        end: end.into(),
        direction: direction.into(),
        ..Default::default()
    };
    let support = |contact: &str, row: &str, gate: bool| Origin {
        name: format!("support of {contact}"),
        what: "a support".into(),
        row: row.into(),
        contact: format!("of.{contact}"),
        gate,
        ..Default::default()
    };
    let expanded = |nodes: Vec<Node>, segments: Vec<Segment>| {
        let mut expanded = Expanded {
            provenance: vec![
                support("drain", "ln", false),
                support("gate", "ln", true),
                support("other", "ln", true),
                support("far", "lp", true),
            ],
            ..Default::default()
        };
        *expanded.graph.get_or_insert_default() = Graph {
            nodes,
            segments,
            ..Default::default()
        };
        expanded
    };
    let corner = |first: &str, second: &str| {
        Failure::Unproven(Unproven {
            lacking: Lacking::Corner(Corner {
                first: first.into(),
                second: second.into(),
                layer: "m1".into(),
                net: "nb".into(),
                distance: 207,
                kind: CornerKind::Space,
                figure: 230,
            }),
            lacks: Vec::new(),
            others: 0,
            ruled_out: None,
        })
    };
    let said = |failure: &Failure, expanded: &Expanded, writer: &str| {
        located(failure, expanded, b"", "f.stk", writer).expect("located")
    };

    let tracks = expanded(
        vec![pin("drain"), pin("gate"), pin("far"), via("dv"), via("gv")],
        vec![
            piece("de", "drain", "dv", Direction::DOWN),
            piece("ge", "gate", "gv", Direction::UP),
        ],
    );
    let strap = "`strap(net(\"nb\"), contacts(ln), gate(ln))`";
    for (first, second) in [
        ("support of gate", "dv"),
        ("dv", "support of gate"),
        ("de", "support of gate"),
        ("gv", "support of drain"),
        ("dv", "ge"),
    ] {
        let words = said(&corner(first, second), &tracks, "diagram");
        assert!(words.contains(strap), "{first}, {second}: {words}");
    }
    // Another row's gate strap, and the contact's own support.
    for (first, second) in [("dv", "support of far"), ("dv", "support of drain")] {
        let words = said(&corner(first, second), &tracks, "diagram");
        assert!(!words.contains("strap("), "{first}, {second}: {words}");
    }
    let words = said(&corner("dv", "support of gate"), &tracks, "script");
    assert!(!words.contains("strap("), "{words}");

    let strapped = expanded(
        vec![pin("drain"), pin("gate"), junction("joint")],
        vec![
            piece("rise", "drain", "joint", Direction::UP),
            piece("bus", "gate", "joint", Direction::RIGHT),
        ],
    );
    let beside = |first: &str, net: &str| {
        Failure::Unproven(Unproven {
            lacking: Lacking::Unseparated(Unseparated {
                first: first.into(),
                first_layer: "m1".into(),
                first_net: net.into(),
                second: "support of other".into(),
                second_layer: "m1".into(),
                second_net: "eh".into(),
                by: By::None,
                gap: 0,
                statement: String::new(),
                one_net: false,
            }),
            lacks: Vec::new(),
            others: 0,
            ruled_out: None,
        })
    };
    // A contact that faces its gate strap is joined to it by one piece.
    let straight = expanded(
        vec![pin("drain"), pin("gate"), via("dv")],
        vec![
            piece("link", "drain", "gate", Direction::UP),
            piece("de", "drain", "dv", Direction::DOWN),
        ],
    );
    // Where every contact faces a gate strap of its own, the bus runs straight
    // from gate strap to gate strap, with no joint.
    let facing = expanded(
        vec![pin("drain"), pin("gate"), pin("drain2"), pin("gate2")],
        vec![
            piece("link", "drain", "gate", Direction::UP),
            piece("link2", "drain2", "gate2", Direction::UP),
            piece("bus", "gate", "gate2", Direction::RIGHT),
        ],
    );
    let facing = |more: Vec<Segment>| {
        let mut of = facing.clone();
        of.provenance.push(support("drain2", "ln", false));
        of.provenance.push(support("gate2", "ln", true));
        let graph = of.graph.get_or_insert_default();
        graph.nodes.push(pin("far"));
        graph.segments.extend(more);
        of
    };
    // A strap on to another row's gate strap is none of the row's own.
    let on = facing(vec![piece("on", "gate", "far", Direction::UP)]);
    let words = said(&beside("on", "nb"), &on, "diagram");
    assert!(!words.contains("on tracks instead"), "{words}");
    let facing = facing(Vec::new());
    for (first, of) in [
        ("bus", &strapped),
        ("rise", &strapped),
        ("joint", &strapped),
        ("link", &straight),
        ("bus", &facing),
        ("link2", &facing),
        ("bus", &on),
    ] {
        let words = said(&beside(first, "nb"), of, "diagram");
        assert!(
            words.contains("`wire(net(\"nb\"), contacts(ln), c)`")
                && words.contains("`wire(net(\"nb\"), gate(ln), c)`"),
            "{first}: {words}"
        );
    }
    // A pair that a strap joins already is told of no strap; one of the row's
    // that none joins is, whatever strap another has.
    let words = said(&corner("dv", "support of gate"), &straight, "diagram");
    assert!(!words.contains("strap(net(\"nb\")"), "{words}");
    let mut two = straight.clone();
    two.provenance.push(support("drain2", "ln", false));
    two.provenance.push(support("gate2", "ln", true));
    let graph = two.graph.get_or_insert_default();
    graph
        .nodes
        .extend([pin("drain2"), pin("gate2"), via("dv2")]);
    graph
        .segments
        .push(piece("de2", "drain2", "dv2", Direction::DOWN));
    // Nor is one whose gate strap no wire joins, as one on a rail.
    let words = said(&corner("dv2", "support of gate2"), &two, "diagram");
    assert!(!words.contains("strap(net(\"nb\")"), "{words}");
    let graph = two.graph.get_or_insert_default();
    graph.nodes.push(via("gv2"));
    graph
        .segments
        .push(piece("ge2", "gate2", "gv2", Direction::UP));
    let words = said(&corner("dv2", "support of gate2"), &two, "diagram");
    assert!(words.contains(strap), "{words}");
    let words = said(&beside("dv", "nb"), &tracks, "diagram");
    assert!(!words.contains("on tracks instead"), "{words}");
}
