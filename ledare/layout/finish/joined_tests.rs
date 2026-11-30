// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which shape stands for a piece, as the old relaxed_rules.py's tests, which
//! reach the pieces through it, don't show: the newest added shape, the
//! least by `_shape_key` of the drawn ones, and the first of two that the
//! key ties.

use super::*;

fn shape(layer: &str, x0: i64, x1: i64, net: &str) -> Shape {
    Shape {
        layer: layer.to_string(),
        rect: Rect::new(x0, 0, x1, 10),
        net: net.to_string(),
        relaxed_strip: false,
    }
}

#[test]
fn the_newest_shape_stands_for_what_it_joins() {
    let mut joined = Joined::default();
    let (a, b, c) = (
        shape("m1", 0, 10, "n"),
        shape("m1", 20, 30, "n"),
        shape("m1", 10, 20, "n"),
    );
    assert_eq!(joined.add(a.clone(), true), Some(0));
    assert_eq!(joined.add(b.clone(), true), Some(1));
    assert_eq!(joined.piece(&a), Some(0));
    assert_eq!(joined.piece(&b), Some(1));
    // `c` touches both: it stands for them all.
    joined.add(c.clone(), true);
    for s in [&a, &b, &c] {
        assert_eq!(joined.piece(s), Some(2));
    }
    // Again, or not a conductor's, or of another net or layer: no join.
    assert_eq!(joined.add(a.clone(), true), None);
    assert_eq!(joined.add(shape("m1", 30, 40, "n"), false), None);
    joined.add(shape("m1", 30, 40, "other"), true);
    joined.add(shape("m2", 30, 40, "n"), true);
    assert_eq!(joined.piece(&a), Some(2));
    assert_eq!(joined.piece(&shape("m1", 30, 40, "other")), Some(3));
    assert_eq!(joined.piece(&shape("m1", 90, 99, "n")), None);
}

#[test]
fn equal_shapes_are_one_but_a_relaxed_strip_is_another() {
    let mut joined = Joined::default();
    let a = shape("m1", 0, 10, "n");
    let strip = Shape {
        relaxed_strip: true,
        ..a.clone()
    };
    joined.add(a.clone(), true);
    assert_eq!(joined.add(strip.clone(), true), Some(1));
    assert_eq!(joined.piece(&a), Some(1));
}

#[test]
fn drawn_shapes_stand_by_the_least_by_shape_key() {
    let mut joined = Joined::default();
    let old = shape("m1", 0, 10, "n");
    joined.add(old.clone(), true);
    let drawn = [shape("m1", 20, 30, "n"), shape("m1", 10, 20, "n")];
    let pieces = Pieces::new(&mut joined, &drawn, std::slice::from_ref(&old));
    for s in [&old, &drawn[0], &drawn[1]] {
        assert_eq!(pieces.find(&mut joined, s, Token::Asked).0, old);
    }
    // A shape apart stands for itself.
    let apart = shape("m1", 50, 60, "n");
    assert_eq!(pieces.find(&mut joined, &apart, Token::Asked).0, apart);
}

#[test]
fn a_tie_of_the_key_keeps_the_first() {
    let mut joined = Joined::default();
    let a = shape("m1", 0, 10, "n");
    let strip = Shape {
        relaxed_strip: true,
        ..a.clone()
    };
    // `_shape_key` ties a shape and its relaxed strip: the first of the
    // two that a join compares stands for both.
    let pieces = Pieces::new(&mut joined, &[a.clone(), strip.clone()], &[]);
    assert_eq!(pieces.find(&mut joined, &strip, Token::Asked).0, a);
    let pieces = Pieces::new(&mut joined, &[strip.clone(), a.clone()], &[]);
    assert_eq!(pieces.find(&mut joined, &a, Token::Asked).0, strip);
}

/// mirrored_test.py's cases of `Shape::key_order`, which held it to
/// the old relaxed_rules.py's `_shape_key` until that went (E-3): every pair of 144
/// shapes, on three layers, one of them not ASCII, eight rectangles in 0..3
/// with each order of two rectangles' edges, three nets and either flag,
/// ordered by layer, rectangle and net, as Python's tuples of them compare,
/// its strs by code point; the flag ties.
#[test]
fn shapes_are_ordered_by_layer_rectangle_and_net_as_pythons_key() {
    let coordinates = [0, 1, 2, 3];
    let spans: Vec<(i64, i64)> = (0..coordinates.len())
        .flat_map(|i| (i + 1..coordinates.len()).map(move |j| (coordinates[i], coordinates[j])))
        .collect();
    let rects: Vec<Rect> = (spans.iter())
        .flat_map(|&(x0, x1)| spans.iter().map(move |&(y0, y1)| Rect::new(x0, y0, x1, y1)))
        .step_by(5)
        .collect();
    let mut shapes = Vec::new();
    for layer in ["m1", "m2", "µ"] {
        for rect in &rects {
            for net in ["", "a", "b"] {
                for relaxed_strip in [false, true] {
                    shapes.push(Shape {
                        layer: layer.to_string(),
                        rect: *rect,
                        net: net.to_string(),
                        relaxed_strip,
                    });
                }
            }
        }
    }
    assert_eq!(shapes.len(), 144);
    let python_key = |s: &Shape| {
        let q = s.rect;
        let layer: Vec<char> = s.layer.chars().collect();
        let net: Vec<char> = s.net.chars().collect();
        (layer, q.x0, q.y0, q.x1, q.y1, net)
    };
    let mut pairs = 0;
    for a in &shapes {
        for b in &shapes {
            assert_eq!(
                a.key_order(b),
                python_key(a).cmp(&python_key(b)),
                "{a:?} {b:?}"
            );
            pairs += 1;
        }
    }
    assert_eq!(pairs, 20_736);
}

#[test]
fn the_object_that_stands_is_the_one_that_the_union_find_chose() {
    // Sol's case: `b` and a copy of it, equal, of which the union-find
    // chooses `b`, held by `joined`, for `d`.
    let mut joined = Joined::default();
    let (a, b, d) = (
        shape("m1", 10, 20, "n"),
        shape("m1", 0, 10, "n"),
        shape("m1", 20, 30, "n"),
    );
    joined.add(a.clone(), true);
    joined.add(b.clone(), true);
    let pieces = Pieces::new(
        &mut joined,
        std::slice::from_ref(&d),
        &[a.clone(), b.clone()],
    );
    // `d` joins `a`'s piece, which `b`, the newest, stands for: `Joined`'s.
    assert_eq!(
        pieces.find(&mut joined, &d, Token::Given(0)),
        (b.clone(), Token::Joined(1))
    );
    // Asked of `b`, `b`'s own stands.
    assert_eq!(
        pieces.find(&mut joined, &b, Token::Given(2)),
        (b, Token::Given(2))
    );
}

#[test]
fn the_joined_shape_that_the_pieces_chose_stands() {
    // The old relaxed_rules_test.py's
    // PiecesTest.test_the_joined_shape_that_the_pieces_chose_stands: `b`,
    // the newest of the two that touch, stands for them both. A shape
    // equal to `b`, which Python's `Shape` made another object by its
    // source alone, is `b` here: its piece's shape is itself, which the
    // binding gave back as the object asked of. With `d` drawn, `d` stands
    // for them all.
    let mut joined = Joined::default();
    let (a, b, d) = (
        shape("m1", 10, 20, "n"),
        shape("m1", 0, 10, "n"),
        shape("m1", 20, 30, "n"),
    );
    joined.add(a.clone(), true);
    joined.add(b.clone(), true);
    assert_eq!(joined.piece(&a), Some(1));
    let alias = b.clone();
    let root = joined.piece(&alias).expect("its piece");
    assert_eq!(joined.shape(root), &alias);
    joined.add(d.clone(), true);
    assert_eq!(joined.piece(&a), Some(2));
    assert_eq!(joined.shape(2), &d);
}
