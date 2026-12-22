// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' checks on 24 seeded scenarios of rows of transistors and taps
//! (scratch's techniques_diff.py, which held the Python and the Rust to
//! each other on 20,000), each answer the old Python's on the same rows,
//! with gf180mcuD's figures; and the corners that no scenario reaches.
//! check_placed_rows_test and draw_techniques_test test them on placed rows.

use super::*;
use std::convert::Infallible;

thread_local! {
    /// The additions that `offsets` made on this thread, which a test
    /// counts so that the offsets are summed in one pass.
    pub(super) static ADDED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A shape: its layer, its rectangle and its net.
type Drawn = (&'static str, (i64, i64, i64, i64), &'static str);
/// A row of transistors' words, left, right, dummies, marks and butting.
type Declared = (
    &'static str,
    Vec<&'static str>,
    Option<Vec<&'static str>>,
    i64,
    Vec<&'static str>,
    bool,
);
/// A device's name, d, g, s, b, fingers and multiplier.
type Device = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i32,
    i32,
);
type Answer = Result<Vec<String>, Refusal<Infallible>>;

pub(super) struct Case {
    shapes: Vec<Drawn>,
    rows: (i64, i64, i64, i64),
    cells: Vec<Option<Declared>>,
    devices: Vec<Device>,
    indices: Option<Vec<i64>>,
    frame: Option<i64>,
    undummied: Answer,
    unbutted: Answer,
    unmarked_sharing: Answer,
}

fn shapes(drawn: &[Drawn]) -> Vec<Shape<'static>> {
    (drawn.iter().enumerate())
        .map(|(k, (layer, (x0, y0, x1, y1), net))| Shape {
            layer,
            rect: Rect::new(*x0, *y0, *x1, *y1),
            net,
            id: k,
            rect_id: k,
        })
        .collect()
}

fn rows(cells: &[Option<Declared>]) -> Vec<Row<'static>> {
    (cells.iter())
        .map(|cell| Row {
            transistors: cell
                .as_ref()
                .map(|(_, left, right, dummies, marks, butted)| Transistors {
                    left: left.clone(),
                    right: right.clone(),
                    dummies: *dummies,
                    marks: marks.clone(),
                    butted: *butted,
                }),
        })
        .collect()
}

/// The rows' words, as their `repr`s gave them, by their places.
fn reprs(cells: &[Option<Declared>]) -> Vec<&'static str> {
    (cells.iter())
        .map(|cell| cell.as_ref().map_or("", |(repr, ..)| *repr))
        .collect()
}

fn devices(listed: &[Device]) -> Vec<(String, Mosfet)> {
    (listed.iter())
        .map(|(name, d, g, s, b, fingers, multiplier)| {
            (
                (*name).to_owned(),
                Mosfet {
                    d: (*d).to_owned(),
                    g: (*g).to_owned(),
                    s: (*s).to_owned(),
                    b: (*b).to_owned(),
                    fingers: *fingers,
                    multiplier: *multiplier,
                    ..Default::default()
                },
            )
        })
        .collect()
}

fn figured(answer: &Answer) -> Result<Vec<String>, Refusal<()>> {
    match answer {
        Ok(found) => Ok(found.clone()),
        Err(Refusal::Empty(empty)) => Err(Refusal::Empty(*empty)),
        Err(Refusal::Index(words)) => Err(Refusal::Index(words)),
        Err(Refusal::Raised(never)) => match *never {},
        // None that the rows' checks refuse with, which read no rules.
        Err(
            other @ (Refusal::Drawn(_)
            | Refusal::Value(_)
            | Refusal::Overflow
            | Refusal::UnreadableLayer(_)
            | Refusal::UnreadableNet(_)
            | Refusal::Key(_)
            | Refusal::Arithmetic(_)),
        ) => {
            panic!("a rows' check refused with {other:?}")
        }
    }
}

fn transistors(left: Vec<&'static str>, dummies: i64, marks: Vec<&'static str>) -> Row<'static> {
    Row {
        transistors: Some(Transistors {
            left,
            right: None,
            dummies,
            marks,
            butted: false,
        }),
    }
}

/// Words that no check may ask: of a row that writes no problem.
fn unasked<E>(k: usize) -> Result<String, E> {
    panic!("row {k}'s words asked where no problem is written")
}

#[test]
fn the_rows_checks_answer_as_the_python_did() {
    for (k, case) in cases().into_iter().enumerate() {
        let shapes = shapes(&case.shapes);
        let (x0, y0, x1, y1) = case.rows;
        let rect = Rect::new(x0, y0, x1, y1);
        let cells = rows(&case.cells);
        let said = reprs(&case.cells);
        let devices = devices(&case.devices);
        let naming = Naming {
            indices: case.indices.as_deref(),
            indices_tuple: false,
            frame: case.frame,
        };
        let mut words = |k: usize| Ok::<_, Infallible>(said[k].to_owned());
        assert_eq!(
            undummied(&shapes, &rect, &cells, &devices, naming, &mut words),
            case.undummied,
            "case {k}: undummied"
        );
        assert_eq!(
            unbutted(&shapes, &rect, &cells, &devices, naming, &mut words),
            case.unbutted,
            "case {k}: unbutted"
        );
        let mut words = |k: usize| Ok::<_, ()>(said[k].to_owned());
        assert_eq!(
            unmarked_sharing(
                &shapes,
                &rect,
                &cells,
                &devices,
                naming,
                |_: &str| Ok(FIGURES),
                &mut words
            ),
            figured(&case.unmarked_sharing),
            "case {k}: unmarked_sharing"
        );
    }
}

#[test]
fn a_rows_words_are_asked_only_where_a_problem_names_it() {
    // A clean row of one finger, and the first scenario's rows, whose
    // problems name some rows: the words of a row that writes no problem
    // are never asked, so that what they would read is never read.
    let channel = Shape {
        layer: "diff",
        rect: Rect::new(0, 0, 100, 100),
        net: "",
        id: 0,
        rect_id: 0,
    };
    let clean = [transistors(vec!["M1"], 0, vec![])];
    let box_ = Rect::new(-10, -10, 200, 200);
    assert_eq!(
        undummied::<Infallible>(
            &[channel],
            &box_,
            &clean,
            &[],
            Naming::default(),
            &mut unasked
        ),
        Ok(vec![])
    );
    assert_eq!(
        unbutted::<Infallible>(
            &[channel],
            &box_,
            &clean,
            &[],
            Naming::default(),
            &mut unasked
        ),
        Ok(vec![])
    );
    // Over every scenario, one reading of a row's words for each problem
    // that names a row; a problem of the bands names none.
    let (mut asked, mut named) = (0, 0);
    for case in cases() {
        let said = reprs(&case.cells);
        let (x0, y0, x1, y1) = case.rows;
        let naming = Naming {
            indices: case.indices.as_deref(),
            indices_tuple: false,
            frame: case.frame,
        };
        let (shapes, rect) = (shapes(&case.shapes), Rect::new(x0, y0, x1, y1));
        let (cells, devices) = (rows(&case.cells), devices(&case.devices));
        let mut words = |k: usize| {
            asked += 1;
            Ok::<_, Infallible>(said[k].to_owned())
        };
        let mut found = undummied(&shapes, &rect, &cells, &devices, naming, &mut words).unwrap();
        found.extend(unbutted(&shapes, &rect, &cells, &devices, naming, &mut words).unwrap());
        named += (found.iter())
            .filter(|p| p.starts_with("rows[") || p.starts_with("frames["))
            .count();
    }
    assert!(named > 0, "the scenarios name rows");
    assert_eq!(asked, named, "one reading of a row's words a problem");
}

#[test]
fn what_a_rows_words_raise_is_the_checks_refusal() {
    let channel = Shape {
        layer: "diff",
        rect: Rect::new(0, 0, 100, 100),
        net: "",
        id: 0,
        rect_id: 0,
    };
    // A row of two dummies with one finger: a problem, which names it.
    let row = [transistors(vec!["M1"], 2, vec![])];
    let mut refused = |_: usize| Err::<String, _>("no words");
    assert_eq!(
        undummied(
            &[channel],
            &Rect::new(-10, -10, 200, 200),
            &row,
            &[],
            Naming::default(),
            &mut refused
        ),
        Err(Refusal::Raised("no words"))
    );
}

#[test]
fn the_figures_are_read_only_once_the_rows_bands_are_found() {
    // No row of transistors, and bands that aren't as many as the rows:
    // the figures, which may refuse, aren't read.
    let tap = Shape {
        layer: "tap",
        rect: Rect::new(0, 0, 100, 100),
        net: "vss",
        id: 0,
        rect_id: 0,
    };
    let rows_rect = Rect::new(-10, -10, 200, 200);
    let refused = |_: &str| Err::<(i64, i64), &str>("no figures");
    let taps = [Row { transistors: None }];
    let mut words = unasked::<&str>;
    assert_eq!(
        unmarked_sharing(
            &[tap],
            &rows_rect,
            &taps,
            &[],
            Naming::default(),
            refused,
            &mut words
        ),
        Ok(vec![])
    );
    let row = [transistors(vec!["M1"], 0, vec![])];
    assert_eq!(
        unmarked_sharing(
            &[],
            &rows_rect,
            &row,
            &[],
            Naming::default(),
            refused,
            &mut words
        ),
        Ok(vec![])
    );
    assert_eq!(
        unmarked_sharing(
            &[tap],
            &rows_rect,
            &row,
            &[],
            Naming::default(),
            refused,
            &mut words
        ),
        Err(Refusal::Raised("no figures"))
    );
}

#[test]
fn a_tuple_of_indices_past_its_end_is_a_tuples_index_error() {
    let channel = Shape {
        layer: "diff",
        rect: Rect::new(0, 0, 100, 100),
        net: "",
        id: 0,
        rect_id: 0,
    };
    let row = [transistors(vec!["M1"], 1, vec![])];
    let naming = Naming {
        indices: Some(&[]),
        indices_tuple: true,
        frame: None,
    };
    assert_eq!(
        undummied::<Infallible>(
            &[channel],
            &Rect::new(-10, -10, 200, 200),
            &row,
            &[],
            naming,
            &mut unasked
        ),
        Err(Refusal::Index("tuple index out of range"))
    );
}

#[test]
fn neighbours_that_overlap_are_an_empty_rectangle_as_pythons_rect_refuses() {
    // M1's channel and M2's overlap: the region between them, from M1's
    // right edge to M2's left, is the rectangle that Python's `Rect`
    // refused as empty, a ValueError in its words.
    let shape = |k: usize, x0, x1| Shape {
        layer: "diff",
        rect: Rect::new(x0, 0, x1, 1000),
        net: "",
        id: k,
        rect_id: k,
    };
    let shapes = [shape(0, 0, 150), shape(1, 100, 250)];
    let row = [transistors(vec!["M1", "M2"], 0, vec!["~"])];
    let one = Mosfet {
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    let devices = [("M1".to_owned(), one.clone()), ("M2".to_owned(), one)];
    let found = unmarked_sharing(
        &shapes,
        &Rect::new(-10, -10, 500, 1010),
        &row,
        &devices,
        Naming::default(),
        |_: &str| Ok::<_, ()>(FIGURES),
        &mut unasked,
    );
    let Err(Refusal::Empty(empty)) = found else {
        panic!("not refused as empty: {found:?}");
    };
    assert_eq!(empty.to_string(), "empty rectangle (0.15, 0)-(0.1, 1) um");
}

#[test]
fn the_offsets_of_a_rows_places_are_summed_in_one_pass() {
    // 16,000 places: their offsets, one addition each, where the Python's
    // sums of every prefix were quadratic.
    let counts: Vec<i128> = (0..16_000).map(|k| k % 3).collect();
    ADDED.with(|added| added.set(0));
    let found = offsets(&counts);
    assert_eq!(ADDED.with(std::cell::Cell::get), counts.len());
    assert_eq!(found.len(), counts.len() + 1);
    assert_eq!(found[0], 0);
    assert_eq!(*found.last().unwrap(), counts.iter().sum::<i128>());
    assert_eq!(found[3], counts[..3].iter().sum::<i128>());
}

#[test]
fn bands_are_joined_where_they_touch_and_given_from_the_top() {
    let s = |layer, y0, y1| Shape {
        layer,
        rect: Rect::new(0, y0, 100, y1),
        net: "",
        id: 0,
        rect_id: 0,
    };
    let shapes = [
        s("diff", 0, 100),
        s("tap", 100, 150),
        s("poly", 500, 600),
        s("diff", 300, 400),
    ];
    assert_eq!(
        bands(&shapes, &Rect::new(-10, -10, 200, 1000)),
        [(300, 400), (0, 150)]
    );
}

/// `undummied` passes on a flared narrow row with dummies because the
/// continuous `base` rectangle touches both the inner dummy channel and the
/// live end channel; removing the base bridge makes `undummied` report it.
#[test]
fn undummied_accepts_flared_narrow_row_with_continuous_base() {
    // 220 nm flared row with 1 dummy each side around 2-finger M1 (s=vss, d=d, g=g, b=vss).
    let drawn: Vec<Drawn> = vec![
        // Left outer end (base + flared pad).
        ("diff", (0, 0, 470, 220), "vss"),
        ("diff", (0, 0, 360, 360), "vss"),
        // Left dummy channel + gate on bulk (vss).
        ("diff", (470, 0, 750, 220), ""),
        ("poly", (470, -220, 750, 440), "vss"),
        // Shared dummy-to-live flared region (continuous base + flared pad).
        ("diff", (750, 0, 1330, 220), "vss"),
        ("diff", (860, 0, 1220, 360), "vss"),
        // Live finger 1 + gate on g.
        ("diff", (1330, 0, 1610, 220), ""),
        ("poly", (1330, -220, 1610, 440), "g"),
        // Internal flared drain region.
        ("diff", (1610, 0, 2190, 220), "d"),
        ("diff", (1720, 0, 2080, 360), "d"),
        // Live finger 2 + gate on g.
        ("diff", (2190, 0, 2470, 220), ""),
        ("poly", (2190, -220, 2470, 440), "g"),
        // Shared live-to-dummy flared region (continuous base + flared pad).
        ("diff", (2470, 0, 3050, 220), "vss"),
        ("diff", (2580, 0, 2940, 360), "vss"),
        // Right dummy channel + gate on bulk (vss).
        ("diff", (3050, 0, 3330, 220), ""),
        ("poly", (3050, -220, 3330, 440), "vss"),
        // Right outer end (base + flared pad).
        ("diff", (3330, 0, 3800, 220), "vss"),
        ("diff", (3440, 0, 3800, 360), "vss"),
    ];
    let cell = [transistors(vec!["M1"], 1, vec![])];
    let devs = devices(&[("M1", "d", "g", "vss", "vss", 2, 1)]);
    let box_ = Rect::new(-100, -300, 4000, 600);
    assert_eq!(
        undummied::<Infallible>(
            &shapes(&drawn),
            &box_,
            &cell,
            &devs,
            Naming::default(),
            &mut unasked
        ),
        Ok(vec![])
    );

    // Dropping the continuous base between the left dummy and live finger
    // leaves only the recessed flared pad (860..1220), which touches neither
    // channel -> `undummied` flags the missing dummy sharing.
    let mut broken = drawn;
    broken.remove(4);
    let mut words = |_: usize| Ok::<_, Infallible>("row(\"M1\", dummies=1)".to_owned());
    let problems = undummied(
        &shapes(&broken),
        &box_,
        &cell,
        &devs,
        Naming::default(),
        &mut words,
    )
    .unwrap();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("shares no diffusion with the end finger")),
        "expected undummied refusal when base bridge is removed: {problems:?}"
    );
}

/// `unbutted` identifies outer-end diffusion shapes by outermost band edges
/// (`left_x0`, `right_x1`) so overlapping flared `[base, pad]` outer ends pass
/// when butted by outer taps, fail when outer taps are missing, and still
/// refuse taps touching inner edges of `base`/`pad` or interior regions.
#[test]
fn unbutted_uses_outermost_band_edges_for_flared_outer_ends() {
    // 220 nm flared butted 2-finger M1 (s=vss, d=d, g=g, b=vss):
    // left outer end base (0..580, 0..220) + pad (0..470, 0..420),
    // right outer end base (2000..2580, 0..220) + pad (2110..2580, 0..420).
    let base_shapes: Vec<Drawn> = vec![
        // Left outer tap at x = -400..0.
        ("tap", (-400, 0, 0, 420), "vss"),
        // Left outer end: base + pad sharing left_x0 = 0.
        ("diff", (0, 0, 580, 220), "vss"),
        ("diff", (0, 0, 470, 420), "vss"),
        // Finger 1.
        ("diff", (580, 0, 860, 220), ""),
        ("poly", (580, -220, 860, 440), "g"),
        // Internal flared drain.
        ("diff", (860, 0, 1500, 220), "d"),
        ("diff", (970, 0, 1390, 420), "d"),
        // Finger 2.
        ("diff", (1500, 0, 1780, 220), ""),
        ("poly", (1500, -220, 1780, 440), "g"),
        // Right outer end: base + pad sharing right_x1 = 2360.
        ("diff", (1780, 0, 2360, 220), "vss"),
        ("diff", (1890, 0, 2360, 420), "vss"),
        // Right outer tap at x = 2360..2760.
        ("tap", (2360, 0, 2760, 420), "vss"),
    ];
    let cell = [Row {
        transistors: Some(Transistors {
            left: vec!["M1"],
            right: None,
            dummies: 0,
            marks: vec![],
            butted: true,
        }),
    }];
    let devs = devices(&[("M1", "d", "g", "vss", "vss", 2, 1)]);
    let box_ = Rect::new(-500, -300, 3000, 600);
    let mut words = |_: usize| Ok::<_, Infallible>("row(\"M1\", butted=True)".to_owned());

    // 1. Clean flared butted row passes.
    assert_eq!(
        unbutted::<Infallible>(
            &shapes(&base_shapes),
            &box_,
            &cell,
            &devs,
            Naming::default(),
            &mut unasked
        ),
        Ok(vec![])
    );

    // 2. Missing right outer tap is reported.
    let mut missing_right = base_shapes.clone();
    missing_right.pop();
    let problems = unbutted(
        &shapes(&missing_right),
        &box_,
        &cell,
        &devs,
        Naming::default(),
        &mut words,
    )
    .unwrap();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("at its right end, no tap butts its source on vss"),
        "{problems:?}"
    );

    // 3. Tap touching the inner right edge of the left outer pad (x = 470) is refused.
    let mut inner_pad_tap = base_shapes.clone();
    inner_pad_tap.push(("tap", (470, 220, 570, 420), "vss"));
    let problems = unbutted(
        &shapes(&inner_pad_tap),
        &box_,
        &cell,
        &devs,
        Naming::default(),
        &mut words,
    )
    .unwrap();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("at its right edge, x = 0.47 um")),
        "expected refusal of inner-edge tap on outer pad: {problems:?}"
    );

    // 4. Tap touching an interior region on bulk is refused.
    let mut interior_bulk: Vec<Drawn> = vec![
        ("tap", (-400, 0, 0, 420), "vss"),
        ("diff", (0, 0, 580, 220), "vss"),
        ("diff", (0, 0, 470, 420), "vss"),
        ("diff", (580, 0, 860, 220), ""),
        ("diff", (860, 0, 1500, 220), "d"),
        ("diff", (1500, 0, 1780, 220), ""),
        // Interior vss region with a bogus tap on its right edge.
        ("diff", (1780, 0, 2420, 220), "vss"),
        ("diff", (1890, 0, 2310, 420), "vss"),
        ("tap", (2310, 220, 2410, 420), "vss"),
        ("diff", (2420, 0, 2700, 220), ""),
        ("diff", (2700, 0, 3280, 220), "vss"),
        ("diff", (2810, 0, 3280, 420), "vss"),
        ("tap", (3280, 0, 3680, 420), "vss"),
    ];
    let problems = unbutted(
        &shapes(&interior_bulk),
        &Rect::new(-500, -300, 4000, 600),
        &cell,
        &devs,
        Naming::default(),
        &mut words,
    )
    .unwrap();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("where the rows butt none, only outside its outer ends")),
        "expected refusal of interior flared pad tap: {problems:?}"
    );
    interior_bulk.clear();
}

/// `unmarked_sharing` passes on Case A (`220 ~ 700 nm`, `220 ~ 830 nm`) and
/// Case B (`220 ~ 300 nm`, `300 ~ 220 nm`, both `~` and `.`, across default /
/// `allow_min_space(layers="poly")` / `allow_min_space(layers="diff")` / both), and
/// reports unmarked stepping when the mark is omitted.
#[test]
fn unmarked_sharing_handles_flared_case_a_and_case_b_steps() {
    let devs = devices(&[
        ("ML", "x", "g", "vss", "vss", 1, 1),
        ("MR", "d", "g", "x", "vss", 1, 1),
    ]);
    let box_ = Rect::new(-100, -300, 3000, 1000);
    let mut words = |_: usize| Ok::<_, ()>("row(\"ML ~ MR\")".to_owned());

    // 1. Case A: `220 ~ 700 nm` ordinary (step_room = 595, end = 485, neck = 110)
    // and `220 ~ 830 nm` butted (step_room = 630, end = 520, neck = 110).
    for (wide_h, step_len, wide_reach) in [(700, 595, 485), (830, 630, 520)] {
        let ch1_x1 = 750;
        let ch2_x0 = ch1_x1 + step_len;
        let drawn: Vec<Drawn> = vec![
            ("diff", (0, 0, 470, 220), "vss"),
            ("diff", (470, 0, ch1_x1, 220), ""),
            ("diff", (ch1_x1, 0, ch2_x0 - wide_reach, 220), "x"),
            ("diff", (ch2_x0 - wide_reach, 0, ch2_x0, wide_h), "x"),
            ("diff", (ch2_x0, 0, ch2_x0 + 280, wide_h), ""),
            ("diff", (ch2_x0 + 280, 0, ch2_x0 + 720, wide_h), "d"),
        ];
        let marked = [transistors(vec!["ML", "MR"], 0, vec!["~"])];
        assert_eq!(
            unmarked_sharing(
                &shapes(&drawn),
                &box_,
                &marked,
                &devs,
                Naming::default(),
                |_: &str| Ok::<_, ()>(FIGURES),
                &mut unasked
            ),
            Ok(vec![]),
            "Case A 220~{wide_h} marked ~"
        );
        let unmarked = [transistors(vec!["ML", "MR"], 0, vec![""])];
        let problems = unmarked_sharing(
            &shapes(&drawn),
            &box_,
            &unmarked,
            &devs,
            Naming::default(),
            |_: &str| Ok::<_, ()>(FIGURES),
            &mut words,
        )
        .unwrap();
        assert_eq!(problems.len(), 1, "Case A 220~{wide_h} unmarked");
        assert!(problems[0].contains("steps between their widths"));
    }

    // 2. Case B: `220 ~ 300 nm` and `300 ~ 220 nm` with both `~` and `.` across
    // all `allow_min_space` lengths (actual drawn 600/110, 590/100, 580/110,
    // 560/100 and bare step_len boundaries 550/110, 540/100).
    for (step_len, neck) in [
        (600, 110),
        (590, 100),
        (580, 110),
        (560, 100),
        (550, 110),
        (540, 100),
    ] {
        for (wl, wr) in [(220, 300), (300, 220)] {
            let ch1_x1 = 750;
            let ch2_x0 = ch1_x1 + step_len;
            let wide_step = if wl > wr {
                (ch1_x1, 0, ch2_x0 - neck, 300)
            } else {
                (ch1_x1 + neck, 0, ch2_x0, 300)
            };
            let drawn: Vec<Drawn> = vec![
                ("diff", (0, 0, 470, wl), "vss"),
                ("diff", (0, 0, 360, 360), "vss"),
                ("diff", (470, 0, ch1_x1, wl), ""),
                // Case B `[base, wide_step, pad]`.
                ("diff", (ch1_x1, 0, ch2_x0, 220), "x"),
                ("diff", wide_step, "x"),
                ("diff", (ch1_x1 + neck, 0, ch2_x0 - neck, 360), "x"),
                ("diff", (ch2_x0, 0, ch2_x0 + 280, wr), ""),
                ("diff", (ch2_x0 + 280, 0, ch2_x0 + 750, wr), "d"),
                ("diff", (ch2_x0 + 280 + neck, 0, ch2_x0 + 750, 360), "d"),
            ];
            for mark in ["~", "."] {
                let marked = [transistors(vec!["ML", "MR"], 0, vec![mark])];
                assert_eq!(
                    unmarked_sharing(
                        &shapes(&drawn),
                        &box_,
                        &marked,
                        &devs,
                        Naming::default(),
                        |_: &str| Ok::<_, ()>(FIGURES),
                        &mut unasked
                    ),
                    Ok(vec![]),
                    "Case B {wl} {mark} {wr} (len={step_len}, neck={neck})"
                );
            }
            let unmarked = [transistors(vec!["ML", "MR"], 0, vec![""])];
            let problems = unmarked_sharing(
                &shapes(&drawn),
                &box_,
                &unmarked,
                &devs,
                Naming::default(),
                |_: &str| Ok::<_, ()>(FIGURES),
                &mut words,
            )
            .unwrap();
            assert_eq!(problems.len(), 1);
            assert!(problems[0].contains("steps between their widths"));
        }
    }
}

pub(super) const FIGURES: (i64, i64) = (440, 100);

pub(super) fn cases() -> Vec<Case> {
    vec![
        Case {
            shapes: vec![
                ("tap", (0, 0, 3000, 1000), "vdd"),
                ("diff", (0, 1000, 300, 2000), ""),
                ("poly", (0, 900, 300, 2100), "vss"),
                ("diff", (300, 1000, 600, 2000), "vdd"),
                ("diff", (600, 1000, 900, 2000), ""),
                ("poly", (600, 900, 900, 2100), "vdd"),
                ("diff", (900, 1000, 1400, 2000), "d"),
                ("diff", (1600, 1000, 1750, 1600), ""),
                ("poly", (1600, 900, 1750, 2100), "d"),
                ("diff", (1750, 1000, 2050, 2000), "d"),
                ("diff", (2250, 1000, 2400, 2000), ""),
                ("poly", (2250, 900, 2400, 2100), "b"),
                ("diff", (2400, 1000, 2700, 2000), "s"),
                ("diff", (2700, 1000, 2850, 2000), ""),
                ("poly", (2700, 900, 2850, 2100), "a"),
                ("diff", (2850, 1000, 3350, 2000), "vdd"),
                ("diff", (3550, 1000, 3700, 2000), ""),
                ("poly", (3550, 900, 3700, 2100), "a"),
                ("diff", (-500, 1000, 0, 2000), "d"),
                ("tap", (-900, 1000, -500, 2000), "vdd"),
                ("tap", (0, 2800, 3000, 3800), "vss"),
            ],
            rows: (-1000, -200, 10000, 4100),
            cells: vec![
                None,
                Some(("row(\"M2\", sd=\"up\", butted=True)", vec!["M2"], None, 0, vec![], true)),
                None,
            ],
            devices: vec![
                ("M1", "vss", "b", "vdd", "vdd", 1, 1),
                ("M3", "vdd", "b", "vss", "vdd", 1, 2),
                ("M4", "d", "vss", "vss", "vdd", 3, 2),
            ],
            indices: Some(vec![0, 2, 4]),
            frame: None,
            undummied: Ok(vec!["the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.1 um, but 3 rows are placed, so the rows' dummies can't be found".to_owned()]),
            unbutted: Ok(vec!["the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.1 um, but 3 rows are placed, so the rows' butted taps can't be found".to_owned()]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("tap", (0, 0, 3000, 1000), "vss"),
                ("diff", (0, 1000, 300, 2000), ""),
                ("poly", (0, 900, 300, 2100), "a"),
                ("diff", (300, 1000, 800, 2000), "vdd"),
                ("diff", (1000, 1200, 1150, 1800), ""),
                ("poly", (1000, 900, 1150, 2100), "d"),
                ("diff", (1150, 1000, 1650, 2000), "s"),
                ("diff", (1850, 1000, 2000, 2000), ""),
                ("poly", (1850, 900, 2000, 2100), "b"),
                ("diff", (2000, 1000, 2300, 1600), ""),
                ("poly", (2000, 900, 2300, 2100), "a"),
                ("diff", (2300, 1000, 2800, 2000), "d"),
                ("diff", (2800, 1000, 2950, 2000), ""),
                ("poly", (2800, 900, 2950, 2100), "d"),
                ("diff", (2950, 1000, 3450, 2000), "d"),
                ("diff", (-500, 1000, 0, 2000), "d"),
            ],
            rows: (-1000, -200, 10000, 2300),
            cells: vec![
                None,
                Some(("row(\"M3\", sd=\"up\")", vec!["M3"], None, 0, vec![], false)),
            ],
            devices: vec![
                ("M1", "s", "b", "vdd", "vss", 3, 1),
                ("M2", "b", "d", "s", "vss", 1, 1),
                ("M3", "a", "b", "d", "vdd", 2, 1),
                ("M4", "b", "d", "a", "vss", 2, 2),
            ],
            indices: None,
            frame: Some(2),
            undummied: Ok(vec!["the rows' diffusion and taps are in 1 bands from y = -0.2 to 2.3 um, but 2 rows are placed, so the rows' dummies can't be found".to_owned()]),
            unbutted: Ok(vec!["the rows' diffusion and taps are in 1 bands from y = -0.2 to 2.3 um, but 2 rows are placed, so the rows' butted taps can't be found".to_owned()]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 1000), ""),
                ("poly", (0, -100, 300, 1100), "b"),
                ("diff", (300, 0, 600, 1000), "vdd"),
                ("diff", (600, 0, 750, 600), ""),
                ("poly", (600, -100, 750, 1100), "d"),
                ("diff", (750, 0, 1050, 1000), "d"),
                ("diff", (1050, 0, 1200, 1000), ""),
                ("poly", (1050, -100, 1200, 1100), "a"),
                ("diff", (1400, 0, 1550, 1000), ""),
                ("poly", (1400, -100, 1550, 1100), "d"),
                ("diff", (1550, 0, 1850, 1000), "a"),
                ("diff", (1850, 0, 2000, 600), ""),
                ("poly", (1850, -100, 2000, 1100), "s"),
                ("diff", (2000, 0, 2300, 1000), "s"),
                ("diff", (2500, 0, 2650, 600), ""),
                ("poly", (2500, -100, 2650, 1100), "b"),
                ("diff", (2650, 0, 2950, 1000), "d"),
                ("diff", (2950, 0, 3100, 1000), ""),
                ("poly", (2950, -100, 3100, 1100), "vdd"),
                ("diff", (-500, 0, 0, 1000), "d"),
                ("diff", (0, 1000, 150, 1600), ""),
                ("poly", (0, 900, 150, 2100), "vdd"),
                ("diff", (350, 1200, 650, 1800), ""),
                ("poly", (350, 900, 650, 2100), "vss"),
                ("diff", (850, 1000, 1150, 2000), ""),
                ("poly", (850, 900, 1150, 2100), "s"),
                ("diff", (1150, 1000, 1450, 2000), "d"),
                ("diff", (1450, 1000, 1600, 2000), ""),
                ("poly", (1450, 900, 1600, 2100), "b"),
                ("diff", (1600, 1000, 1900, 2000), ""),
                ("poly", (1600, 900, 1900, 2100), "b"),
                ("diff", (-500, 1000, 0, 2000), "s"),
                ("diff", (0, 2500, 150, 3500), ""),
                ("poly", (0, 2400, 150, 3600), "a"),
                ("diff", (150, 2500, 650, 3500), "b"),
                ("diff", (650, 2700, 950, 3300), ""),
                ("poly", (650, 2400, 950, 3600), "vdd"),
                ("diff", (950, 2500, 1450, 3500), "d"),
                ("diff", (1450, 2500, 1600, 3100), ""),
                ("poly", (1450, 2400, 1600, 3600), "d"),
                ("diff", (1600, 2500, 1900, 3100), ""),
                ("poly", (1600, 2400, 1900, 3600), "vss"),
                ("diff", (2100, 2500, 2250, 3500), ""),
                ("poly", (2100, 2400, 2250, 3600), "s"),
                ("diff", (2250, 2500, 2750, 3500), "vdd"),
                ("diff", (2750, 2700, 3050, 3300), ""),
                ("poly", (2750, 2400, 3050, 3600), "s"),
                ("diff", (3050, 2500, 3350, 3500), ""),
                ("poly", (3050, 2400, 3350, 3600), "vss"),
                ("diff", (3350, 2500, 3650, 3500), "vss"),
                ("diff", (-500, 2500, 0, 3500), "a"),
            ],
            rows: (-1000, -200, 10000, 4300),
            cells: vec![
                Some(("row(\"M3 ~ M2\", sd=\"up\", dummies=1)", vec!["M3", "M2"], None, 1, vec!["~"], false)),
                Some(("row(\"M4 ~ M2\", sd=\"down\")", vec!["M4", "M2"], None, 0, vec!["~"], false)),
                Some(("row(\"M4\", sd=\"down\", dummies=1)", vec!["M4"], None, 1, vec![], false)),
            ],
            devices: vec![
                ("M1", "s", "b", "vss", "vdd", 1, 1),
                ("M2", "b", "d", "d", "vss", 1, 1),
                ("M3", "d", "vdd", "vdd", "vss", 1, 1),
                ("M4", "s", "d", "vdd", "vss", 2, 1),
            ],
            indices: None,
            frame: None,
            undummied: Ok(vec!["the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.3 um, but 3 rows are placed, so the rows' dummies can't be found".to_owned()]),
            unbutted: Ok(vec!["the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.3 um, but 3 rows are placed, so the rows' butted taps can't be found".to_owned()]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 1000), ""),
                ("poly", (0, -100, 300, 1100), "vss"),
                ("diff", (300, 0, 800, 1000), "vss"),
                ("diff", (1000, 0, 1150, 1000), ""),
                ("poly", (1000, -100, 1150, 1100), "vdd"),
                ("diff", (1150, 0, 1450, 1000), "vdd"),
                ("diff", (1650, 0, 1800, 600), ""),
                ("poly", (1650, -100, 1800, 1100), "vss"),
                ("diff", (1800, 0, 2100, 1000), "s"),
                ("diff", (2100, 0, 2400, 1000), ""),
                ("poly", (2100, -100, 2400, 1100), "s"),
                ("diff", (2400, 0, 2900, 1000), "d"),
                ("diff", (2900, 0, 3050, 600), ""),
                ("poly", (2900, -100, 3050, 1100), "d"),
                ("diff", (-500, 0, 0, 1000), "b"),
                ("tap", (-900, 0, -500, 1000), "vdd"),
            ],
            rows: (-1000, -200, 10000, 1800),
            cells: vec![
                Some(("row(\"M2 ~ M2 M4\", sd=\"up\")", vec!["M2", "M2", "M4"], None, 0, vec!["~", ""], false)),
            ],
            devices: vec![
                ("M1", "b", "a", "a", "vdd", 1, 2),
                ("M2", "vss", "vdd", "vss", "vss", 1, 1),
                ("M3", "s", "b", "b", "vss", 3, 1),
                ("M4", "d", "d", "b", "vss", 2, 1),
            ],
            indices: None,
            frame: Some(0),
            undummied: Ok(vec!["frames[0].rows[0], row(\"M2 ~ M2 M4\", sd=\"up\"): at its left end, its outer finger, at x = 0 um, has its gate on vss and diffusion of b and vss beside it, so it isn't the end finger, M2's, with its gate on vdd and diffusion of vss beside it: the row has other than 0 dummies at that end".to_owned(), "frames[0].rows[0], row(\"M2 ~ M2 M4\", sd=\"up\"): at its right end, its outer finger, at x = 2.9 um, has its gate on d and diffusion of d beside it, so it isn't the end finger, M4's, with its gate on d and diffusion of b and d beside it: the row has other than 0 dummies at that end".to_owned()]),
            unbutted: Ok(vec!["frames[0].rows[0], row(\"M2 ~ M2 M4\", sd=\"up\"): a tap on vdd butts its diffusion on b at x = -0.5 to 0 um, where a butted tap butts a source on its body's net, vss".to_owned(), "frames[0].rows[0], row(\"M2 ~ M2 M4\", sd=\"up\"): a tap on vdd butts its diffusion, which the row doesn't state butted".to_owned()]),
            unmarked_sharing: Ok(vec!["frames[0].rows[0], row(\"M2 ~ M2 M4\", sd=\"up\"): its band has 5 fingers within its dummies, where its devices' places have 2, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 150, 1000), ""),
                ("poly", (0, -100, 150, 1100), "vss"),
                ("diff", (150, 0, 650, 1000), "a"),
                ("diff", (-500, 0, 0, 1000), "d"),
                ("tap", (650, 0, 1050, 1000), "vdd"),
                ("diff", (0, 1500, 300, 2500), ""),
                ("poly", (0, 1400, 300, 2600), "s"),
                ("diff", (300, 1500, 800, 2500), "vdd"),
                ("diff", (800, 1500, 950, 2500), ""),
                ("poly", (800, 1400, 950, 2600), "vss"),
                ("diff", (950, 1500, 1250, 2500), "d"),
                ("diff", (1250, 1500, 1550, 2500), ""),
                ("poly", (1250, 1400, 1550, 2600), "a"),
                ("diff", (-500, 1500, 0, 2500), "s"),
                ("diff", (0, 3300, 150, 4300), ""),
                ("poly", (0, 3200, 150, 4400), "b"),
                ("diff", (150, 3300, 650, 4300), "d"),
                ("diff", (-500, 3300, 0, 4300), "b"),
                ("tap", (650, 3300, 1050, 4300), "vss"),
            ],
            rows: (-1000, -200, 10000, 5100),
            cells: vec![
                Some(("row(\"M4 M3 | M3 M4\", sd=\"down\", dummies=1)", vec!["M4", "M3"], Some(vec!["M3", "M4"]), 1, vec![], false)),
                Some(("row(\"M1 ~ M1\", sd=\"down\", dummies=1)", vec!["M1", "M1"], None, 1, vec!["~"], false)),
                Some(("row(\"M1 M1\", sd=\"down\", dummies=1, butted=True)", vec!["M1", "M1"], None, 1, vec![], true)),
            ],
            devices: vec![
                ("M1", "b", "b", "vdd", "vss", 1, 1),
                ("M2", "vdd", "vss", "vss", "vdd", 2, 1),
                ("M4", "d", "vss", "vdd", "vss", 3, 1),
            ],
            indices: Some(vec![0, 2, 4]),
            frame: None,
            undummied: Ok(vec!["rows[0], row(\"M4 M3 | M3 M4\", sd=\"down\", dummies=1): at its left end, it has 1 finger, too few for 1 dummy and an end finger".to_owned(), "rows[0], row(\"M4 M3 | M3 M4\", sd=\"down\", dummies=1): at its right end, it has 1 finger, too few for 1 dummy and an end finger".to_owned(), "rows[2], row(\"M1 ~ M1\", sd=\"down\", dummies=1): at its left end, the finger at x = 0 um has its gate on s, not the bulk, vss".to_owned(), "rows[2], row(\"M1 ~ M1\", sd=\"down\", dummies=1): at its right end, the finger at x = 1.25 um has its gate on a, not the bulk, vss".to_owned(), "rows[4], row(\"M1 M1\", sd=\"down\", dummies=1, butted=True): at its left end, it has 1 finger, too few for 1 dummy and an end finger".to_owned(), "rows[4], row(\"M1 M1\", sd=\"down\", dummies=1, butted=True): at its right end, it has 1 finger, too few for 1 dummy and an end finger".to_owned()]),
            unbutted: Ok(vec!["rows[0], row(\"M4 M3 | M3 M4\", sd=\"down\", dummies=1): a tap on vss butts its diffusion on d at x = 0.15 to 0.65 um, where a butted tap butts a source on its body's net, vss".to_owned(), "rows[0], row(\"M4 M3 | M3 M4\", sd=\"down\", dummies=1): a tap on vss butts its diffusion, which the row doesn't state butted".to_owned(), "rows[4], row(\"M1 M1\", sd=\"down\", dummies=1, butted=True): a tap on vdd butts its diffusion on a at x = 0.15 to 0.65 um, where a butted tap butts a source on its body's net, vss".to_owned()]),
            unmarked_sharing: Err(Refusal::Index("list index out of range")),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 150, 600), ""),
                ("poly", (0, -100, 150, 1100), "b"),
                ("diff", (150, 0, 650, 1000), "a"),
                ("diff", (850, 0, 1000, 600), ""),
                ("poly", (850, -100, 1000, 1100), "b"),
                ("diff", (1000, 0, 1300, 1000), "s"),
                ("diff", (-500, 0, 0, 1000), "a"),
            ],
            rows: (-1000, -200, 10000, 1800),
            cells: vec![
                Some(("row(\"M3\", sd=\"down\", dummies=2)", vec!["M3"], None, 2, vec![], false)),
            ],
            devices: vec![
                ("M1", "a", "vss", "b", "vdd", 2, 2),
                ("M2", "b", "a", "b", "vdd", 1, 1),
                ("M3", "a", "vss", "s", "vss", 2, 1),
                ("M4", "s", "vss", "vss", "vss", 2, 1),
            ],
            indices: Some(vec![0]),
            frame: None,
            undummied: Ok(vec!["rows[0], row(\"M3\", sd=\"down\", dummies=2): at its left end, it has 2 fingers, too few for 2 dummies and an end finger".to_owned(), "rows[0], row(\"M3\", sd=\"down\", dummies=2): at its right end, it has 2 fingers, too few for 2 dummies and an end finger".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["rows[0], row(\"M3\", sd=\"down\", dummies=2): its band has 0 fingers within its dummies, where its devices' places have 2, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 600), ""),
                ("poly", (0, -100, 300, 1100), "d"),
                ("diff", (300, 0, 800, 1000), "vss"),
                ("diff", (800, 0, 950, 600), ""),
                ("poly", (800, -100, 950, 1100), "a"),
                ("diff", (950, 0, 1450, 1000), "a"),
                ("diff", (1450, 0, 1600, 600), ""),
                ("poly", (1450, -100, 1600, 1100), "vdd"),
                ("diff", (1600, 0, 1900, 1000), "vss"),
                ("diff", (1900, 0, 2050, 1000), ""),
                ("poly", (1900, -100, 2050, 1100), "b"),
                ("diff", (2050, 0, 2350, 1000), "vdd"),
                ("diff", (2350, 0, 2500, 1000), ""),
                ("poly", (2350, -100, 2500, 1100), "s"),
                ("diff", (2500, 0, 2800, 1000), "vdd"),
                ("diff", (2800, 0, 2950, 1000), ""),
                ("poly", (2800, -100, 2950, 1100), "a"),
                ("diff", (2950, 0, 3450, 1000), "s"),
                ("diff", (3650, 0, 3800, 1000), ""),
                ("poly", (3650, -100, 3800, 1100), "vss"),
                ("diff", (3800, 0, 4100, 1000), "d"),
                ("diff", (4100, 0, 4250, 1000), ""),
                ("poly", (4100, -100, 4250, 1100), "vdd"),
                ("diff", (4250, 0, 4550, 1000), "a"),
                ("diff", (-500, 0, 0, 1000), "d"),
            ],
            rows: (-1000, -200, 10000, 1800),
            cells: vec![
                Some(("row(\"M3\", sd=\"up\", dummies=1, butted=True)", vec!["M3"], None, 1, vec![], true)),
            ],
            devices: vec![
                ("M2", "a", "a", "vdd", "vss", 3, 1),
                ("M4", "vdd", "d", "vdd", "vss", 3, 1),
            ],
            indices: Some(vec![0]),
            frame: Some(0),
            undummied: Ok(vec!["frames[0].rows[0], row(\"M3\", sd=\"up\", dummies=1, butted=True): at its left end, the finger at x = 0 um has its gate on d, not the bulk, ".to_owned(), "frames[0].rows[0], row(\"M3\", sd=\"up\", dummies=1, butted=True): at its right end, the finger at x = 4.1 um has its gate on vdd, not the bulk, ".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 1000), ""),
                ("poly", (0, -100, 300, 1100), "b"),
                ("diff", (300, 0, 600, 1000), "vss"),
                ("diff", (-500, 0, 0, 1000), "d"),
                ("tap", (800, 0, 1200, 1000), "vdd"),
                ("diff", (0, 1000, 150, 2000), ""),
                ("poly", (0, 900, 150, 2100), "b"),
                ("diff", (350, 1000, 500, 2000), ""),
                ("poly", (350, 900, 500, 2100), "a"),
                ("diff", (500, 1000, 800, 2000), "vdd"),
                ("diff", (800, 1000, 950, 2000), ""),
                ("poly", (800, 900, 950, 2100), "b"),
                ("diff", (950, 1000, 1450, 2000), "vdd"),
                ("diff", (1650, 1000, 1800, 2000), ""),
                ("poly", (1650, 900, 1800, 2100), "d"),
                ("diff", (2000, 1200, 2300, 1800), ""),
                ("poly", (2000, 900, 2300, 2100), "vdd"),
                ("diff", (-500, 1000, 0, 2000), "a"),
            ],
            rows: (-1000, -200, 10000, 2300),
            cells: vec![
                Some(("row(\"M2\", sd=\"up\", dummies=1)", vec!["M2"], None, 1, vec![], false)),
                Some(("row(\"M2 / M2 ~ M3\", sd=\"down\", dummies=2)", vec!["M2", "M2", "M3"], None, 2, vec!["/", "~"], false)),
            ],
            devices: vec![
                ("M2", "vdd", "a", "b", "vss", 1, 1),
                ("M3", "a", "vdd", "d", "vdd", 1, 1),
                ("M4", "a", "s", "b", "vss", 2, 1),
            ],
            indices: None,
            frame: Some(0),
            undummied: Ok(vec!["the rows' diffusion and taps are in 1 bands from y = -0.2 to 2.3 um, but 2 rows are placed, so the rows' dummies can't be found".to_owned()]),
            unbutted: Ok(vec!["the rows' diffusion and taps are in 1 bands from y = -0.2 to 2.3 um, but 2 rows are placed, so the rows' butted taps can't be found".to_owned()]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 150, 1000), ""),
                ("poly", (0, -100, 150, 1100), "a"),
                ("diff", (350, 0, 500, 600), ""),
                ("poly", (350, -100, 500, 1100), "vss"),
                ("diff", (500, 0, 1000, 1000), "a"),
                ("diff", (1200, 0, 1350, 600), ""),
                ("poly", (1200, -100, 1350, 1100), "b"),
                ("diff", (1350, 0, 1850, 1000), "vss"),
                ("diff", (2050, 0, 2200, 1000), ""),
                ("poly", (2050, -100, 2200, 1100), "d"),
                ("diff", (2200, 0, 2700, 1000), "b"),
                ("diff", (2900, 0, 3200, 1000), ""),
                ("poly", (2900, -100, 3200, 1100), "vss"),
                ("diff", (3200, 0, 3500, 1000), "s"),
                ("diff", (-500, 0, 0, 1000), "vss"),
            ],
            rows: (-1000, -200, 10000, 1800),
            cells: vec![
                Some(("row(\"M2 | M2\", sd=\"up\")", vec!["M2"], Some(vec!["M2"]), 0, vec![], false)),
            ],
            devices: vec![
                ("M1", "b", "a", "s", "vss", 1, 1),
                ("M2", "d", "d", "d", "vdd", 3, 1),
                ("M3", "vdd", "vss", "s", "vss", 1, 1),
                ("M4", "vss", "vss", "s", "vss", 3, 1),
            ],
            indices: None,
            frame: Some(0),
            undummied: Ok(vec!["frames[0].rows[0], row(\"M2 | M2\", sd=\"up\"): at its left end, its outer finger, at x = 0 um, has its gate on a and diffusion of vss beside it, so it isn't the end finger, M2's, with its gate on d and diffusion of d beside it: the row has other than 0 dummies at that end".to_owned(), "frames[0].rows[0], row(\"M2 | M2\", sd=\"up\"): at its right end, its outer finger, at x = 2.9 um, has its gate on vss and diffusion of s beside it, so it isn't the end finger, M2's, with its gate on d and diffusion of d beside it: the row has other than 0 dummies at that end".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["frames[0].rows[0], row(\"M2 | M2\", sd=\"up\"): its band has 5 fingers within its dummies, where its devices' places have 2, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 150, 1000), ""),
                ("poly", (0, -100, 150, 1100), "d"),
                ("diff", (150, 0, 650, 1000), "d"),
                ("diff", (650, 0, 950, 1000), ""),
                ("poly", (650, -100, 950, 1100), "vdd"),
                ("diff", (-500, 0, 0, 1000), "a"),
                ("tap", (0, 1500, 3000, 2500), "vss"),
            ],
            rows: (-1000, -200, 10000, 2800),
            cells: vec![
                Some(("row(\"M3 ~ M1 M2\", sd=\"down\")", vec!["M3", "M1", "M2"], None, 0, vec!["~", ""], false)),
                None,
            ],
            devices: vec![
                ("M1", "b", "b", "s", "vss", 2, 1),
                ("M2", "b", "d", "d", "vdd", 1, 1),
                ("M3", "a", "b", "d", "vss", 1, 2),
                ("M4", "vdd", "b", "a", "vss", 2, 1),
            ],
            indices: None,
            frame: None,
            undummied: Ok(vec!["rows[0], row(\"M3 ~ M1 M2\", sd=\"down\"): at its left end, it has 0 fingers, too few for 0 dummies and an end finger".to_owned(), "rows[0], row(\"M3 ~ M1 M2\", sd=\"down\"): at its right end, it has 0 fingers, too few for 0 dummies and an end finger".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["rows[0], row(\"M3 ~ M1 M2\", sd=\"down\"): its band has 0 fingers within its dummies, where its devices' places have 5, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (-500, 0, 0, 1000), "s"),
                ("tap", (0, 0, 400, 1000), "vss"),
                ("diff", (0, 1500, 150, 2100), ""),
                ("poly", (0, 1400, 150, 2600), "b"),
                ("diff", (150, 1500, 650, 2500), "s"),
                ("diff", (650, 1500, 950, 2500), ""),
                ("poly", (650, 1400, 950, 2600), "a"),
                ("diff", (950, 1500, 1450, 2500), "vss"),
                ("diff", (1650, 1500, 1800, 2100), ""),
                ("poly", (1650, 1400, 1800, 2600), "vdd"),
                ("diff", (1800, 1500, 2100, 2500), "d"),
                ("diff", (2100, 1500, 2250, 2500), ""),
                ("poly", (2100, 1400, 2250, 2600), "d"),
                ("diff", (2250, 1500, 2750, 2500), "d"),
                ("diff", (2950, 1500, 3100, 2500), ""),
                ("poly", (2950, 1400, 3100, 2600), "s"),
                ("diff", (3100, 1500, 3250, 2500), ""),
                ("poly", (3100, 1400, 3250, 2600), "d"),
                ("diff", (3250, 1500, 3400, 2500), ""),
                ("poly", (3250, 1400, 3400, 2600), "a"),
                ("diff", (3400, 1500, 3700, 2500), "a"),
                ("diff", (3700, 1500, 3850, 2500), ""),
                ("poly", (3700, 1400, 3850, 2600), "vss"),
                ("diff", (-500, 1500, 0, 2500), "s"),
                ("diff", (100, 3100, 200, 3200), ""),
            ],
            rows: (-1000, -200, 10000, 3300),
            cells: vec![
                Some(("row(\"M4\", sd=\"down\", butted=True)", vec!["M4"], None, 0, vec![], true)),
                Some(("row(\"M1\", sd=\"up\")", vec!["M1"], None, 0, vec![], false)),
            ],
            devices: vec![
                ("M1", "vdd", "s", "a", "vdd", 1, 1),
                ("M3", "vss", "a", "vdd", "vss", 1, 1),
                ("M4", "vdd", "vdd", "vdd", "vdd", 1, 1),
            ],
            indices: Some(vec![0, 2]),
            frame: Some(2),
            undummied: Ok(vec!["the rows' diffusion and taps are in 3 bands from y = -0.2 to 3.3 um, but 2 rows are placed, so the rows' dummies can't be found".to_owned()]),
            unbutted: Ok(vec!["the rows' diffusion and taps are in 3 bands from y = -0.2 to 3.3 um, but 2 rows are placed, so the rows' butted taps can't be found".to_owned()]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 1000), ""),
                ("poly", (0, -100, 300, 1100), "a"),
                ("diff", (300, 0, 450, 1000), ""),
                ("poly", (300, -100, 450, 1100), "a"),
                ("diff", (450, 0, 750, 600), ""),
                ("poly", (450, -100, 750, 1100), "s"),
                ("diff", (750, 0, 1050, 1000), "d"),
                ("diff", (1050, 0, 1200, 600), ""),
                ("poly", (1050, -100, 1200, 1100), "vdd"),
                ("diff", (1200, 0, 1700, 1000), "s"),
                ("diff", (1700, 0, 1850, 1000), ""),
                ("poly", (1700, -100, 1850, 1100), "d"),
                ("diff", (1850, 0, 2150, 1000), "vss"),
                ("diff", (2150, 0, 2450, 1000), ""),
                ("poly", (2150, -100, 2450, 1100), "vss"),
                ("diff", (2450, 0, 2950, 1000), "s"),
                ("diff", (2950, 0, 3250, 600), ""),
                ("poly", (2950, -100, 3250, 1100), "s"),
                ("diff", (-500, 0, 0, 1000), "a"),
                ("tap", (3250, 0, 3650, 1000), "vdd"),
                ("diff", (0, 1500, 150, 2100), ""),
                ("poly", (0, 1400, 150, 2600), "vss"),
                ("diff", (150, 1500, 450, 2500), ""),
                ("poly", (150, 1400, 450, 2600), "d"),
                ("diff", (450, 1500, 750, 2500), "vdd"),
                ("diff", (950, 1500, 1100, 2500), ""),
                ("poly", (950, 1400, 1100, 2600), "vss"),
                ("diff", (1100, 1500, 1600, 2500), "vdd"),
                ("diff", (1600, 1500, 1750, 2100), ""),
                ("poly", (1600, 1400, 1750, 2600), "a"),
                ("diff", (1750, 1500, 1900, 2100), ""),
                ("poly", (1750, 1400, 1900, 2600), "vdd"),
                ("diff", (1900, 1500, 2050, 2100), ""),
                ("poly", (1900, 1400, 2050, 2600), "b"),
                ("diff", (-500, 1500, 0, 2500), "vdd"),
            ],
            rows: (-1000, -200, 10000, 2800),
            cells: vec![
                Some(("row(\"M3 ~ M3\", sd=\"up\", dummies=2)", vec!["M3", "M3"], None, 2, vec!["~"], false)),
                Some(("row(\"M4 M1 / M2\", sd=\"up\", dummies=2)", vec!["M4", "M1", "M2"], None, 2, vec!["", "/"], false)),
            ],
            devices: vec![
                ("M1", "b", "a", "a", "vss", 2, 2),
                ("M2", "d", "vdd", "vdd", "vdd", 1, 2),
                ("M3", "s", "d", "a", "vss", 3, 1),
                ("M4", "b", "d", "vss", "vdd", 2, 1),
            ],
            indices: None,
            frame: Some(0),
            undummied: Ok(vec!["frames[0].rows[0], row(\"M3 ~ M3\", sd=\"up\", dummies=2): at its left end, the finger at x = 0.15 um has its gate on d, not the bulk, vss".to_owned(), "frames[0].rows[0], row(\"M3 ~ M3\", sd=\"up\", dummies=2): at its right end, the finger at x = 1.9 um has its gate on b, not the bulk, vss".to_owned(), "frames[0].rows[1], row(\"M4 M1 / M2\", sd=\"up\", dummies=2): at its left end, the finger at x = 0 um has its gate on a, not the bulk, vdd".to_owned(), "frames[0].rows[1], row(\"M4 M1 / M2\", sd=\"up\", dummies=2): at its right end, the finger at x = 2.95 um has its gate on s, not the bulk, vdd".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["frames[0].rows[0], row(\"M3 ~ M3\", sd=\"up\", dummies=2): between M3 and M3, the step stands 0 um from the narrower finger's gate, less than poly's space to diffusion, 0.1 um".to_owned(), "frames[0].rows[1], row(\"M4 M1 / M2\", sd=\"up\", dummies=2): its band has 3 fingers within its dummies, where its devices' places have 8, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 150, 1000), ""),
                ("poly", (0, -100, 150, 1100), "d"),
                ("diff", (150, 0, 450, 1000), "vdd"),
                ("diff", (450, 0, 600, 1000), ""),
                ("poly", (450, -100, 600, 1100), "a"),
                ("diff", (800, 0, 1100, 1000), ""),
                ("poly", (800, -100, 1100, 1100), "s"),
                ("diff", (1300, 0, 1600, 1000), ""),
                ("poly", (1300, -100, 1600, 1100), "vss"),
                ("diff", (1600, 0, 1900, 1000), "a"),
                ("diff", (1900, 0, 2050, 1000), ""),
                ("poly", (1900, -100, 2050, 1100), "d"),
                ("diff", (-500, 0, 0, 1000), "b"),
                ("tap", (-900, 0, -500, 1000), "vdd"),
            ],
            rows: (-1000, -200, 10000, 1300),
            cells: vec![
                Some(("row(\"M3 ~ M2 M2\", sd=\"down\")", vec!["M3", "M2", "M2"], None, 0, vec!["~", ""], false)),
            ],
            devices: vec![
                ("M1", "b", "a", "vss", "vss", 1, 1),
                ("M2", "vdd", "b", "vdd", "vdd", 1, 2),
                ("M3", "b", "s", "vss", "vss", 1, 2),
                ("M4", "vss", "s", "vdd", "vss", 1, 1),
            ],
            indices: Some(vec![0]),
            frame: None,
            undummied: Ok(vec!["rows[0], row(\"M3 ~ M2 M2\", sd=\"down\"): at its left end, its outer finger, at x = 0 um, has its gate on d and diffusion of b and vdd beside it, so it isn't the end finger, M3's, with its gate on s and diffusion of b and vss beside it: the row has other than 0 dummies at that end".to_owned(), "rows[0], row(\"M3 ~ M2 M2\", sd=\"down\"): at its right end, its outer finger, at x = 1.9 um, has its gate on d and diffusion of a beside it, so it isn't the end finger, M2's, with its gate on b and diffusion of vdd beside it: the row has other than 0 dummies at that end".to_owned()]),
            unbutted: Ok(vec!["rows[0], row(\"M3 ~ M2 M2\", sd=\"down\"): a tap on vdd butts its diffusion on b at x = -0.5 to 0 um, where a butted tap butts a source on its body's net, vss".to_owned(), "rows[0], row(\"M3 ~ M2 M2\", sd=\"down\"): a tap on vdd butts its diffusion, which the row doesn't state butted".to_owned()]),
            unmarked_sharing: Ok(vec!["rows[0], row(\"M3 ~ M2 M2\", sd=\"down\"): its band has 5 fingers within its dummies, where its devices' places have 4, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("tap", (0, 0, 3000, 1000), "vss"),
                ("diff", (-500, 1500, 0, 2500), "vdd"),
            ],
            rows: (-1000, -200, 10000, 3600),
            cells: vec![
                None,
                Some(("row(\"M4\", sd=\"down\")", vec!["M4"], None, 0, vec![], false)),
            ],
            devices: vec![
                ("M2", "d", "d", "a", "vdd", 3, 1),
                ("M3", "b", "d", "s", "vdd", 3, 1),
                ("M4", "vdd", "vss", "a", "vss", 3, 2),
            ],
            indices: None,
            frame: None,
            undummied: Ok(vec!["rows[1], row(\"M4\", sd=\"down\"): at its left end, it has 0 fingers, too few for 0 dummies and an end finger".to_owned(), "rows[1], row(\"M4\", sd=\"down\"): at its right end, it has 0 fingers, too few for 0 dummies and an end finger".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["rows[1], row(\"M4\", sd=\"down\"): its band has 0 fingers within its dummies, where its devices' places have 6, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 1000), ""),
                ("poly", (0, -100, 300, 1100), "b"),
                ("diff", (300, 0, 450, 1000), ""),
                ("poly", (300, -100, 450, 1100), "vss"),
                ("diff", (650, 0, 950, 1000), ""),
                ("poly", (650, -100, 950, 1100), "a"),
                ("diff", (950, 0, 1450, 1000), "s"),
                ("diff", (-500, 0, 0, 1000), "vss"),
                ("diff", (0, 1500, 150, 2500), ""),
                ("poly", (0, 1400, 150, 2600), "b"),
                ("diff", (150, 1500, 450, 2500), "vdd"),
                ("diff", (650, 1500, 800, 2100), ""),
                ("poly", (650, 1400, 800, 2600), "d"),
                ("diff", (800, 1500, 950, 2500), ""),
                ("poly", (800, 1400, 950, 2600), "d"),
                ("diff", (950, 1500, 1100, 2500), ""),
                ("poly", (950, 1400, 1100, 2600), "vdd"),
                ("diff", (1100, 1500, 1250, 2500), ""),
                ("poly", (1100, 1400, 1250, 2600), "a"),
                ("diff", (1250, 1500, 1400, 2100), ""),
                ("poly", (1250, 1400, 1400, 2600), "vss"),
                ("diff", (1400, 1500, 1700, 2500), "b"),
                ("diff", (1700, 1700, 1850, 2300), ""),
                ("poly", (1700, 1400, 1850, 2600), "vss"),
                ("diff", (1850, 1500, 2150, 2500), "vdd"),
                ("diff", (2150, 1700, 2300, 2300), ""),
                ("poly", (2150, 1400, 2300, 2600), "vdd"),
                ("diff", (2300, 1500, 2600, 2500), "vdd"),
                ("diff", (-500, 1500, 0, 2500), "vdd"),
            ],
            rows: (-1000, -200, 10000, 2800),
            cells: vec![
                Some(("row(\"M1\", sd=\"up\", dummies=2)", vec!["M1"], None, 2, vec![], false)),
                Some(("row(\"M3 M4\", sd=\"up\", dummies=1)", vec!["M3", "M4"], None, 1, vec![], false)),
            ],
            devices: vec![
                ("M2", "vdd", "d", "vdd", "vss", 2, 2),
                ("M4", "s", "b", "vdd", "vdd", 1, 1),
            ],
            indices: None,
            frame: Some(2),
            undummied: Ok(vec!["frames[2].rows[0], row(\"M1\", sd=\"up\", dummies=2): at its left end, the finger at x = 0 um has its gate on b, not the bulk, ".to_owned(), "frames[2].rows[0], row(\"M1\", sd=\"up\", dummies=2): at its right end, the finger at x = 2.15 um has its gate on vdd, not the bulk, ".to_owned(), "frames[2].rows[1], row(\"M3 M4\", sd=\"up\", dummies=1): at its left end, the finger at x = 0 um has its gate on b, not the bulk, ".to_owned(), "frames[2].rows[1], row(\"M3 M4\", sd=\"up\", dummies=1): at its right end, the finger at x = 0.65 um has its gate on a, not the bulk, ".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 1000), ""),
                ("poly", (0, -100, 300, 1100), "vss"),
                ("diff", (-500, 0, 0, 1000), "s"),
                ("tap", (500, 0, 900, 1000), "vss"),
            ],
            rows: (-1000, -200, 10000, 1800),
            cells: vec![
                Some(("row(\"M1 M1\", sd=\"up\", dummies=2, butted=True)", vec!["M1", "M1"], None, 2, vec![], true)),
            ],
            devices: vec![
                ("M1", "vss", "b", "a", "vss", 1, 2),
                ("M2", "d", "b", "vss", "vdd", 3, 1),
                ("M3", "a", "d", "b", "vss", 2, 1),
            ],
            indices: None,
            frame: Some(2),
            undummied: Ok(vec!["frames[2].rows[0], row(\"M1 M1\", sd=\"up\", dummies=2, butted=True): at its left end, it has 1 finger, too few for 2 dummies and an end finger".to_owned(), "frames[2].rows[0], row(\"M1 M1\", sd=\"up\", dummies=2, butted=True): at its right end, it has 1 finger, too few for 2 dummies and an end finger".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["frames[2].rows[0], row(\"M1 M1\", sd=\"up\", dummies=2, butted=True): its band has 0 fingers within its dummies, where its devices' places have 2, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (-500, 0, 0, 1000), "b"),
                ("tap", (-900, 0, -500, 1000), "vss"),
                ("tap", (0, 0, 400, 1000), "vss"),
            ],
            rows: (-1000, -200, 10000, 1300),
            cells: vec![
                Some(("row(\"M4 ~ M2\", sd=\"up\")", vec!["M4", "M2"], None, 0, vec!["~"], false)),
            ],
            devices: vec![
                ("M1", "vss", "s", "vdd", "vss", 1, 1),
                ("M3", "d", "a", "s", "vss", 2, 2),
            ],
            indices: Some(vec![0]),
            frame: None,
            undummied: Ok(vec!["rows[0], row(\"M4 ~ M2\", sd=\"up\"): at its left end, it has 0 fingers, too few for 0 dummies and an end finger".to_owned(), "rows[0], row(\"M4 ~ M2\", sd=\"up\"): at its right end, it has 0 fingers, too few for 0 dummies and an end finger".to_owned()]),
            unbutted: Ok(vec!["rows[0], row(\"M4 ~ M2\", sd=\"up\"): a tap on vss butts its diffusion on b at x = -0.5 to 0 um, where a butted tap butts a source on its body's net, ".to_owned(), "rows[0], row(\"M4 ~ M2\", sd=\"up\"): a tap on vss butts its diffusion on b at x = -0.5 to 0 um, where a butted tap butts a source on its body's net, ".to_owned(), "rows[0], row(\"M4 ~ M2\", sd=\"up\"): a tap on vss butts its diffusion, which the row doesn't state butted".to_owned()]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 150, 1000), ""),
                ("poly", (0, -100, 150, 1100), "d"),
                ("diff", (150, 0, 300, 1000), ""),
                ("poly", (150, -100, 300, 1100), "s"),
                ("diff", (300, 0, 800, 1000), "b"),
                ("diff", (1000, 0, 1150, 600), ""),
                ("poly", (1000, -100, 1150, 1100), "vdd"),
                ("diff", (1150, 0, 1450, 1000), "vdd"),
                ("diff", (1650, 0, 1800, 1000), ""),
                ("poly", (1650, -100, 1800, 1100), "s"),
                ("diff", (1800, 0, 2300, 1000), "vss"),
                ("diff", (2300, 0, 2450, 1000), ""),
                ("poly", (2300, -100, 2450, 1100), "vdd"),
                ("diff", (2450, 0, 2750, 600), ""),
                ("poly", (2450, -100, 2750, 1100), "d"),
                ("diff", (-500, 0, 0, 1000), "s"),
                ("tap", (2750, 0, 3150, 1000), "vdd"),
                ("diff", (0, 1500, 150, 2100), ""),
                ("poly", (0, 1400, 150, 2600), "a"),
                ("diff", (350, 1500, 500, 2500), ""),
                ("poly", (350, 1400, 500, 2600), "d"),
                ("diff", (500, 1500, 1000, 2500), "a"),
                ("diff", (1000, 1500, 1150, 2500), ""),
                ("poly", (1000, 1400, 1150, 2600), "vss"),
                ("diff", (1150, 1500, 1450, 2500), "vss"),
                ("diff", (1450, 1500, 1600, 2500), ""),
                ("poly", (1450, 1400, 1600, 2600), "vdd"),
                ("diff", (1600, 1500, 2100, 2500), "vss"),
                ("diff", (2300, 1500, 2450, 2500), ""),
                ("poly", (2300, 1400, 2450, 2600), "b"),
                ("diff", (2450, 1500, 2750, 2500), "d"),
                ("diff", (2750, 1500, 2900, 2500), ""),
                ("poly", (2750, 1400, 2900, 2600), "vdd"),
                ("diff", (2900, 1500, 3200, 2500), "vdd"),
                ("diff", (3400, 1500, 3550, 2100), ""),
                ("poly", (3400, 1400, 3550, 2600), "b"),
                ("diff", (-500, 1500, 0, 2500), "vss"),
                ("tap", (3550, 1500, 3950, 2500), "vss"),
                ("diff", (-500, 3300, 0, 4300), "vdd"),
            ],
            rows: (-1000, -200, 10000, 4600),
            cells: vec![
                Some(("row(\"M2 M3 ~ M2\", sd=\"down\", dummies=1)", vec!["M2", "M3", "M2"], None, 1, vec!["", "~"], false)),
                Some(("row(\"M2 ~ M4\", sd=\"up\", dummies=2)", vec!["M2", "M4"], None, 2, vec!["~"], false)),
                Some(("row(\"M1 M1\", sd=\"up\", dummies=2)", vec!["M1", "M1"], None, 2, vec![], false)),
            ],
            devices: vec![
                ("M1", "s", "a", "a", "vss", 2, 1),
                ("M2", "vss", "a", "vss", "vdd", 2, 2),
                ("M3", "d", "vdd", "d", "vss", 1, 2),
                ("M4", "vss", "s", "vss", "vdd", 2, 2),
            ],
            indices: None,
            frame: Some(2),
            undummied: Ok(vec!["frames[2].rows[0], row(\"M2 M3 ~ M2\", sd=\"down\", dummies=1): at its left end, it has 0 fingers, too few for 1 dummy and an end finger".to_owned(), "frames[2].rows[0], row(\"M2 M3 ~ M2\", sd=\"down\", dummies=1): at its right end, it has 0 fingers, too few for 1 dummy and an end finger".to_owned(), "frames[2].rows[1], row(\"M2 ~ M4\", sd=\"up\", dummies=2): at its left end, the finger at x = 0 um has its gate on a, not the bulk, vdd".to_owned(), "frames[2].rows[1], row(\"M2 ~ M4\", sd=\"up\", dummies=2): at its right end, the finger at x = 3.4 um has its gate on b, not the bulk, vdd".to_owned(), "frames[2].rows[2], row(\"M1 M1\", sd=\"up\", dummies=2): at its left end, the finger at x = 0 um has its gate on d, not the bulk, vss".to_owned(), "frames[2].rows[2], row(\"M1 M1\", sd=\"up\", dummies=2): at its right end, the finger at x = 2.45 um has its gate on d, not the bulk, vss".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["frames[2].rows[0], row(\"M2 M3 ~ M2\", sd=\"down\", dummies=1): its band has 0 fingers within its dummies, where its devices' places have 4, so the diffusion between them can't be checked against its marks".to_owned(), "frames[2].rows[1], row(\"M2 ~ M4\", sd=\"up\", dummies=2): its band has 3 fingers within its dummies, where its devices' places have 5, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 150, 600), ""),
                ("poly", (0, -100, 150, 1100), "s"),
                ("diff", (150, 0, 450, 1000), "vdd"),
                ("diff", (450, 0, 750, 1000), ""),
                ("poly", (450, -100, 750, 1100), "vdd"),
                ("diff", (750, 0, 1050, 1000), "b"),
                ("diff", (1250, 0, 1400, 600), ""),
                ("poly", (1250, -100, 1400, 1100), "vdd"),
                ("diff", (1400, 0, 1900, 1000), "vdd"),
                ("diff", (1900, 0, 2050, 600), ""),
                ("poly", (1900, -100, 2050, 1100), "a"),
                ("diff", (2050, 0, 2550, 1000), "b"),
                ("diff", (2550, 0, 2700, 600), ""),
                ("poly", (2550, -100, 2700, 1100), "vss"),
                ("diff", (2700, 0, 3200, 1000), "d"),
                ("diff", (3400, 200, 3700, 800), ""),
                ("poly", (3400, -100, 3700, 1100), "d"),
                ("diff", (3700, 0, 4200, 1000), "vss"),
                ("diff", (-500, 0, 0, 1000), "vss"),
                ("tap", (-900, 0, -500, 1000), "vss"),
                ("tap", (4400, 0, 4800, 1000), "vdd"),
                ("tap", (0, 1800, 3000, 2800), "vss"),
            ],
            rows: (-1000, -200, 10000, 3600),
            cells: vec![
                Some(("row(\"M2\", sd=\"up\")", vec!["M2"], None, 0, vec![], false)),
                None,
            ],
            devices: vec![
                ("M2", "a", "d", "vdd", "vdd", 2, 1),
                ("M3", "vdd", "a", "a", "vss", 1, 1),
                ("M4", "d", "a", "vdd", "vss", 2, 1),
            ],
            indices: Some(vec![0, 2]),
            frame: Some(0),
            undummied: Ok(vec!["frames[0].rows[0], row(\"M2\", sd=\"up\"): at its left end, it has 0 fingers, too few for 0 dummies and an end finger".to_owned(), "frames[0].rows[0], row(\"M2\", sd=\"up\"): at its right end, it has 0 fingers, too few for 0 dummies and an end finger".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["frames[0].rows[0], row(\"M2\", sd=\"up\"): its band has 0 fingers within its dummies, where its devices' places have 2, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("tap", (0, 0, 3000, 1000), "vss"),
            ],
            rows: (-1000, -200, 10000, 2100),
            cells: vec![
                None,
            ],
            devices: vec![
                ("M2", "d", "b", "s", "vss", 1, 1),
                ("M3", "s", "a", "vdd", "vss", 3, 2),
                ("M4", "d", "vss", "a", "vss", 3, 1),
            ],
            indices: Some(vec![0]),
            frame: None,
            undummied: Ok(vec![]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 1000), ""),
                ("poly", (0, -100, 300, 1100), "vss"),
                ("diff", (300, 0, 800, 1000), "vdd"),
                ("diff", (-500, 0, 0, 1000), "s"),
                ("tap", (-900, 0, -500, 1000), "vdd"),
            ],
            rows: (-1000, -200, 10000, 1800),
            cells: vec![
                Some(("row(\"M2\", sd=\"up\")", vec!["M2"], None, 0, vec![], false)),
            ],
            devices: vec![
                ("M1", "a", "vdd", "b", "vss", 3, 1),
                ("M2", "d", "vss", "a", "vss", 1, 1),
                ("M4", "d", "s", "d", "vdd", 3, 2),
            ],
            indices: Some(vec![0]),
            frame: Some(0),
            undummied: Ok(vec!["frames[0].rows[0], row(\"M2\", sd=\"up\"): at its left end, its outer finger, at x = 0 um, has its gate on vss and diffusion of s and vdd beside it, so it isn't the end finger, M2's, with its gate on vss and diffusion of a and d beside it: the row has other than 0 dummies at that end".to_owned(), "frames[0].rows[0], row(\"M2\", sd=\"up\"): at its right end, its outer finger, at x = 0 um, has its gate on vss and diffusion of s and vdd beside it, so it isn't the end finger, M2's, with its gate on vss and diffusion of a and d beside it: the row has other than 0 dummies at that end".to_owned()]),
            unbutted: Ok(vec!["frames[0].rows[0], row(\"M2\", sd=\"up\"): a tap on vdd butts its diffusion on s at x = -0.5 to 0 um, where a butted tap butts a source on its body's net, vss".to_owned(), "frames[0].rows[0], row(\"M2\", sd=\"up\"): a tap on vdd butts its diffusion, which the row doesn't state butted".to_owned()]),
            unmarked_sharing: Ok(vec![]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 300, 1000), ""),
                ("poly", (0, -100, 300, 1100), "vdd"),
                ("diff", (300, 0, 800, 1000), "b"),
                ("diff", (800, 0, 950, 600), ""),
                ("poly", (800, -100, 950, 1100), "d"),
                ("diff", (950, 0, 1100, 1000), ""),
                ("poly", (950, -100, 1100, 1100), "d"),
                ("diff", (1100, 0, 1400, 1000), "d"),
                ("diff", (1400, 200, 1700, 800), ""),
                ("poly", (1400, -100, 1700, 1100), "a"),
                ("diff", (1700, 0, 2200, 1000), "d"),
                ("diff", (2400, 0, 2550, 1000), ""),
                ("poly", (2400, -100, 2550, 1100), "a"),
                ("diff", (2550, 0, 2850, 1000), "b"),
                ("diff", (2850, 0, 3150, 600), ""),
                ("poly", (2850, -100, 3150, 1100), "vdd"),
                ("diff", (3150, 0, 3300, 1000), ""),
                ("poly", (3150, -100, 3300, 1100), "b"),
                ("diff", (3300, 0, 3600, 1000), "b"),
                ("diff", (-500, 0, 0, 1000), "b"),
                ("tap", (-900, 0, -500, 1000), "vdd"),
                ("tap", (3600, 0, 4000, 1000), "vss"),
                ("tap", (0, 1500, 3000, 2500), "vss"),
                ("tap", (0, 3000, 3000, 4000), "vss"),
            ],
            rows: (-1000, -200, 10000, 5100),
            cells: vec![
                Some(("row(\"M1\", sd=\"down\", dummies=2)", vec!["M1"], None, 2, vec![], false)),
                None,
                None,
            ],
            devices: vec![
                ("M1", "a", "vdd", "vdd", "vdd", 2, 1),
                ("M2", "vss", "vss", "d", "vdd", 3, 1),
                ("M3", "vdd", "b", "vdd", "vdd", 1, 2),
                ("M4", "vdd", "d", "a", "vdd", 3, 1),
            ],
            indices: None,
            frame: None,
            undummied: Ok(vec!["rows[0], row(\"M1\", sd=\"down\", dummies=2): at its left end, it has 0 fingers, too few for 2 dummies and an end finger".to_owned(), "rows[0], row(\"M1\", sd=\"down\", dummies=2): at its right end, it has 0 fingers, too few for 2 dummies and an end finger".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["rows[0], row(\"M1\", sd=\"down\", dummies=2): its band has 0 fingers within its dummies, where its devices' places have 2, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("diff", (0, 0, 150, 1000), ""),
                ("poly", (0, -100, 150, 1100), "d"),
                ("diff", (150, 0, 450, 1000), "vss"),
                ("diff", (450, 200, 600, 800), ""),
                ("poly", (450, -100, 600, 1100), "vss"),
                ("diff", (600, 0, 1100, 1000), "a"),
                ("diff", (-500, 0, 0, 1000), "d"),
                ("tap", (-900, 0, -500, 1000), "vdd"),
                ("diff", (0, 1800, 150, 2400), ""),
                ("poly", (0, 1700, 150, 2900), "a"),
                ("diff", (150, 1800, 650, 2800), "d"),
                ("diff", (850, 1800, 1000, 2800), ""),
                ("poly", (850, 1700, 1000, 2900), "s"),
                ("diff", (1000, 1800, 1150, 2400), ""),
                ("poly", (1000, 1700, 1150, 2900), "s"),
                ("diff", (1150, 1800, 1300, 2800), ""),
                ("poly", (1150, 1700, 1300, 2900), "d"),
                ("diff", (1300, 2000, 1450, 2600), ""),
                ("poly", (1300, 1700, 1450, 2900), "a"),
                ("diff", (1450, 1800, 1750, 2800), "d"),
                ("diff", (1750, 1800, 1900, 2400), ""),
                ("poly", (1750, 1700, 1900, 2900), "s"),
                ("diff", (1900, 1800, 2050, 2800), ""),
                ("poly", (1900, 1700, 2050, 2900), "s"),
                ("diff", (2050, 1800, 2200, 2800), ""),
                ("poly", (2050, 1700, 2200, 2900), "vss"),
                ("diff", (2200, 1800, 2700, 2800), "b"),
                ("diff", (-500, 1800, 0, 2800), "vss"),
                ("tap", (0, 3300, 3000, 4300), "vss"),
            ],
            rows: (-1000, -200, 10000, 5400),
            cells: vec![
                Some(("row(\"M4\", sd=\"down\", dummies=2)", vec!["M4"], None, 2, vec![], false)),
                Some(("row(\"M3 M3 | M3 M3\", sd=\"up\", dummies=1, butted=True)", vec!["M3", "M3"], Some(vec!["M3", "M3"]), 1, vec![], true)),
                None,
            ],
            devices: vec![
                ("M1", "b", "vss", "vdd", "vss", 1, 1),
                ("M2", "vss", "vdd", "a", "vdd", 1, 1),
                ("M4", "vss", "a", "vss", "vss", 1, 1),
            ],
            indices: None,
            frame: Some(2),
            undummied: Ok(vec!["frames[2].rows[0], row(\"M4\", sd=\"down\", dummies=2): at its left end, it has 0 fingers, too few for 2 dummies and an end finger".to_owned(), "frames[2].rows[0], row(\"M4\", sd=\"down\", dummies=2): at its right end, it has 0 fingers, too few for 2 dummies and an end finger".to_owned(), "frames[2].rows[1], row(\"M3 M3 | M3 M3\", sd=\"up\", dummies=1, butted=True): at its left end, the finger at x = 0 um has its gate on a, not the bulk, ".to_owned(), "frames[2].rows[1], row(\"M3 M3 | M3 M3\", sd=\"up\", dummies=1, butted=True): at its right end, the finger at x = 2.05 um has its gate on vss, not the bulk, ".to_owned()]),
            unbutted: Ok(vec![]),
            unmarked_sharing: Ok(vec!["frames[2].rows[0], row(\"M4\", sd=\"down\", dummies=2): its band has 0 fingers within its dummies, where its devices' places have 1, so the diffusion between them can't be checked against its marks".to_owned()]),
        },
        Case {
            shapes: vec![
                ("tap", (0, 0, 3000, 1000), "vss"),
                ("tap", (0, 1800, 3000, 2800), "vss"),
                ("diff", (0, 2800, 150, 3400), ""),
                ("poly", (0, 2700, 150, 3900), "vss"),
                ("diff", (150, 2800, 650, 3800), "vdd"),
                ("diff", (-500, 2800, 0, 3800), "a"),
            ],
            rows: (-1000, -200, 10000, 4900),
            cells: vec![
                None,
                None,
                Some(("row(\"M2 ~ M2 M1\", sd=\"down\")", vec!["M2", "M2", "M1"], None, 0, vec!["~", ""], false)),
            ],
            devices: vec![
                ("M1", "vss", "b", "a", "vdd", 1, 1),
                ("M2", "vdd", "a", "vdd", "vss", 3, 1),
                ("M3", "vdd", "s", "a", "vdd", 1, 1),
                ("M4", "s", "d", "a", "vss", 1, 2),
            ],
            indices: Some(vec![0, 2, 4]),
            frame: None,
            undummied: Ok(vec!["the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.9 um, but 3 rows are placed, so the rows' dummies can't be found".to_owned()]),
            unbutted: Ok(vec!["the rows' diffusion and taps are in 2 bands from y = -0.2 to 4.9 um, but 3 rows are placed, so the rows' butted taps can't be found".to_owned()]),
            unmarked_sharing: Ok(vec![]),
        },
    ]
}
