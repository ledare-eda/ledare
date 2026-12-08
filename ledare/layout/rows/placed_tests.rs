// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the Python tests, which test the crate through placed.py and
//! facing.py, don't reach: the gaps' words, and
//! `aligned`'s answers and errors where its rows hold what no placement
//! gives.

use super::*;

#[test]
fn gaps_format_pinned_and_minimum_distances() {
    assert_eq!(Gap::Pinned(0).to_string(), "0");
    assert_eq!(Gap::Pinned(-5).to_string(), "-5");
    assert_eq!(Gap::AtLeast(0).to_string(), "auto");
    assert_eq!(Gap::AtLeast(250).to_string(), "at_least(250)");
}

#[test]
fn aligned_rows_by_frame() {
    let frames = ["a", "b"];
    let rows = ["a", "a", "b", "b", "b"];
    let names = ["t", "u", "v", "w", "x"];
    let at = |align: Option<&Align>| aligned(&frames, &rows, &names, align);
    assert_eq!(at(Some(&Align::Top)), Ok(vec![0, 2]));
    assert_eq!(at(Some(&Align::Bottom)), Ok(vec![1, 4]));
    let named = Align::Named(vec!["u".into(), "w".into()]);
    assert_eq!(at(Some(&named)), Ok(vec![1, 3]));
    let none: [&str; 0] = [];
    assert_eq!(aligned(&none, &rows, &names, None), Ok(vec![]));
}

#[test]
fn alignment_refuses_missing_rows_and_wrong_row_counts() {
    let rows = ["a", "a"];
    let names = ["t", "u"];
    assert_eq!(
        aligned(&["a", "b"], &rows, &names, Some(&Align::Top)),
        Err(Unaligned::NoRows("b".into()))
    );
    assert_eq!(aligned(&["a"], &rows, &names, None), Err(Unaligned::Index));
    let named = Align::Named(vec!["v".into()]);
    assert_eq!(
        aligned(&["a"], &rows, &names, Some(&named)),
        Err(Unaligned::Unnamed)
    );
}

#[test]
fn align_links_handles_trees_and_refuses_cycles_or_missing_rows() {
    let frames = ["f0", "f1", "f2"];
    let rows = ["f0", "f0", "f1", "f1", "f2", "f2"];
    let names = ["a0", "b0", "a1", "b1", "a2", "b2"];
    // Non-monotone tree: f0 -- f2 -- f1, returned in topological parent-before-child order.
    let links = Align::Links(vec![
        AlignLink {
            frame: 1,
            reference: 2,
            row: "a1".into(),
            ref_row: "a2".into(),
        },
        AlignLink {
            frame: 2,
            reference: 0,
            row: "b2".into(),
            ref_row: "b0".into(),
        },
    ]);
    assert_eq!(
        align_links(&frames, &rows, &names, Some(&links)),
        Ok(vec![(2, 0, 5, 1), (1, 2, 2, 4)])
    );
    assert_eq!(
        aligned(&frames, &rows, &names, Some(&links)),
        Ok(vec![1, 2, 5])
    );
    // Cycle f1 -> f2 -> f1 is refused.
    let cycle = Align::Links(vec![
        AlignLink {
            frame: 1,
            reference: 2,
            row: "a1".into(),
            ref_row: "a2".into(),
        },
        AlignLink {
            frame: 2,
            reference: 1,
            row: "b2".into(),
            ref_row: "b1".into(),
        },
    ]);
    assert!(matches!(
        align_links(&frames, &rows, &names, Some(&cycle)),
        Err(Unaligned::InvalidLinks(msg)) if msg.contains("form a cycle")
    ));
    // Unknown row name is refused.
    let unknown = Align::Links(vec![
        AlignLink {
            frame: 1,
            reference: 0,
            row: "nope".into(),
            ref_row: "a0".into(),
        },
        AlignLink {
            frame: 2,
            reference: 0,
            row: "b2".into(),
            ref_row: "b0".into(),
        },
    ]);
    assert!(matches!(
        align_links(&frames, &rows, &names, Some(&unknown)),
        Err(Unaligned::InvalidLinks(msg)) if msg.contains("names nope, which is no row of it")
    ));
    // Wrong link count, out-of-range frame, duplicate frame, and empty frame are refused.
    let short = Align::Links(vec![AlignLink {
        frame: 1,
        reference: 0,
        row: "a1".into(),
        ref_row: "a0".into(),
    }]);
    assert!(matches!(
        align_links(&frames, &rows, &names, Some(&short)),
        Err(Unaligned::InvalidLinks(msg)) if msg.contains("gives 1 links for 3 frames")
    ));
    let out_of_range = Align::Links(vec![
        AlignLink {
            frame: 1,
            reference: 9,
            row: "a1".into(),
            ref_row: "a0".into(),
        },
        AlignLink {
            frame: 2,
            reference: 0,
            row: "b2".into(),
            ref_row: "b0".into(),
        },
    ]);
    assert!(matches!(
        align_links(&frames, &rows, &names, Some(&out_of_range)),
        Err(Unaligned::InvalidLinks(msg)) if msg.contains("out of range")
    ));
    let duplicate = Align::Links(vec![
        AlignLink {
            frame: 1,
            reference: 0,
            row: "a1".into(),
            ref_row: "a0".into(),
        },
        AlignLink {
            frame: 1,
            reference: 2,
            row: "b1".into(),
            ref_row: "b2".into(),
        },
    ]);
    assert!(matches!(
        align_links(&frames, &rows, &names, Some(&duplicate)),
        Err(Unaligned::InvalidLinks(msg)) if msg.contains("links it more than once")
    ));
    assert!(matches!(
        align_links(&["f0", "f1", "empty"], &rows, &names, Some(&links)),
        Err(Unaligned::InvalidLinks(msg)) if msg.contains("frame empty holds no row")
    ));
}

#[test]
fn two_shapes_face_each_other_where_they_stand_nearer_than_their_space() {
    // The old mirrored_test.py's small cases of `Facing.faces`'s copy, its
    // Python (facing.py's `b.y0 < a.y1 + space and a.y0 < b.y1 + space`)
    // gone: every pair of rectangles with corners in 0..3, each order of
    // their edges, ties too, at spaces of 0, 1 and 2; and at the ends of 64
    // bits, where the sums pass them.
    use geometry::Rect;
    let spans: Vec<(i64, i64)> = (0..4)
        .flat_map(|a| ((a + 1)..4).map(move |b| (a, b)))
        .collect();
    let rects: Vec<Rect> = (spans.iter())
        .flat_map(|&(x0, x1)| spans.iter().map(move |&(y0, y1)| Rect::new(x0, y0, x1, y1)))
        .collect();
    let edges: Edges = ((String::new(), 0), (String::new(), 0));
    let facing = |a: Rect, b: Rect, space: i64| facing::Facing {
        left: a,
        right: b,
        space,
        left_edges: edges.clone(),
        right_edges: edges.clone(),
        plate: "",
        across: false,
    };
    let mut cases = 0;
    for &a in &rects {
        for &b in &rects {
            for space in 0..3 {
                let expected = b.y0 < a.y1 + space && a.y0 < b.y1 + space;
                assert_eq!(facing(a, b, space).faces(), expected, "{a:?} {b:?} {space}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 36 * 36 * 3);
    let high = Rect::new(0, i64::MAX - 1, 1, i64::MAX);
    let low = Rect::new(0, i64::MIN, 1, i64::MIN + 1);
    assert!(facing(high, high, i64::MAX).faces());
    assert!(facing(high, high, 0).faces());
    assert!(!facing(low, high, 0).faces());
    assert!(!facing(low, high, i64::MAX).faces());
    // Spans one apart at each end of 64 bits, where a float's 53 bits would
    // round them together, at spaces that tie, pass and overflow the sums:
    // the integers' answers, exactly.
    let ends: Vec<(i64, i64)> = [i64::MAX - 3, i64::MIN]
        .iter()
        .flat_map(|&base| (0..3).flat_map(move |a| ((a + 1)..4).map(move |b| (base + a, base + b))))
        .collect();
    for &(a0, a1) in &ends {
        for &(b0, b1) in &ends {
            for space in [0, 1, 2, i64::MAX - 1, i64::MAX] {
                let (a, b) = (Rect::new(0, a0, 1, a1), Rect::new(0, b0, 1, b1));
                let wide = |v: i64| i128::from(v);
                let expected =
                    wide(b0) < wide(a1) + wide(space) && wide(a0) < wide(b1) + wide(space);
                assert_eq!(facing(a, b, space).faces(), expected, "{a:?} {b:?} {space}");
            }
        }
    }
}
