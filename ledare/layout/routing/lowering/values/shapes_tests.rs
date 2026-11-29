// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A shape compares and hashes without its source, as cell.py's `Shape`
//! does, and keeps it: in a set the first of two that differ only in their
//! source stays.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};

use super::*;

fn shape(source: i32) -> Shape {
    Shape {
        source,
        ..Shape::new("m1", Rect::new(0, 0, 10, 20), "a")
    }
}

#[test]
fn shapes_that_differ_only_in_their_source_are_equal_and_hash_alike() {
    let (block, generated) = (shape(2), shape(1));
    assert_eq!(block, generated);
    let hasher = RandomState::new();
    assert_eq!(hasher.hash_one(&block), hasher.hash_one(&generated));
    // Every field but the source counts.
    for other in [
        Shape {
            layer: "m2".into(),
            ..shape(2)
        },
        Shape {
            rect: Rect::new(0, 0, 10, 21),
            ..shape(2)
        },
        Shape {
            net: "b".into(),
            ..shape(2)
        },
        Shape {
            relaxed_strip: true,
            ..shape(2)
        },
    ] {
        assert_ne!(block, other);
    }
}

#[test]
fn a_set_keeps_the_first_shape_and_its_source() {
    // A set of two shapes that differ only in their source, 2 and then 1,
    // holds one, whose source is 2.
    let mut set = HashSet::new();
    assert!(set.insert(shape(2)));
    assert!(!set.insert(shape(1)));
    let kept: Vec<i32> = set.iter().map(|s| s.source).collect();
    assert_eq!(kept, [2]);
    assert_eq!(
        Shape::new("m1", Rect::new(0, 0, 10, 20), "a").source,
        UNKNOWN
    );
}
