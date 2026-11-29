// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `flatten`: the order, the instances' places, a scope's
// head, the names, the dummies' plan, and the count tests of a wide cell.

use super::*;
use std::cell::Cell;

#[test]
fn subcells_are_flattened_in_their_names_order_as_python_sorted_them() {
    // "Z" before "a", "é" after both, a lone surrogate (U+DC80, as
    // "surrogatepass" writes it) between "퟿" (U+D7FF) and "" (U+E000),
    // and two of one name in their order.
    let names: [&[u8]; 7] = [
        "a".as_bytes(),
        "é".as_bytes(),
        "Z".as_bytes(),
        &[0xed, 0xb2, 0x80],
        "\u{e000}".as_bytes(),
        "\u{d7ff}".as_bytes(),
        "a".as_bytes(),
    ];
    assert_eq!(order(&names), vec![2, 0, 6, 1, 5, 3, 4]);
    assert_eq!(order(&[]), Vec::<usize>::new());
}

#[test]
fn a_scopes_head_is_what_stands_before_its_first_slash() {
    assert_eq!(head(b"X1/X2/X3"), b"X1");
    assert_eq!(head(b"X1"), b"X1");
    assert_eq!(head(b""), b"");
    assert_eq!(head(b"/X"), b"");
}

#[test]
fn a_name_is_placed_once_and_free_again_once_its_instance_is_removed() {
    let mut names = Names::new(["S1", "X", "X", "S2"]);
    assert!(!names.place("X"));
    names.remove(&"X");
    // One of the two Xs is still there, as `list.remove` takes one.
    assert!(!names.place("X"));
    names.remove(&"X");
    assert!(names.place("X"));
    assert!(!names.place("X"));
    names.remove(&"S1");
    assert!(names.place("S1"));
    // Removing a name that none has is nothing.
    names.remove(&"none");
    assert!(names.place("none"));
}

#[test]
fn an_instance_placed_twice_is_moved_twice_and_no_other_is_read() {
    let mut slots = Slots::new(["b", "a", "b", "c"]);
    assert_eq!(slots.take(&"b"), Some(0));
    assert_eq!(slots.take(&"b"), Some(2));
    assert_eq!(slots.take(&"b"), None);
    assert_eq!(slots.take(&"c"), Some(3));
    assert_eq!(slots.take(&"none"), None);
    assert_eq!(slots.take(&"a"), Some(1));
}

#[test]
fn a_dummy_joins_the_first_of_its_kind_or_takes_the_next_free_name() {
    let taken: HashSet<Vec<u8>> = ["dummy1", "dummy3", "M1"]
        .iter()
        .map(|name| name.as_bytes().to_vec())
        .collect();
    let mut dummies = Dummies::new(["a", "b", "a"], taken);
    assert_eq!(dummies.place("a"), Dummy::Joined(0));
    assert_eq!(dummies.place("b"), Dummy::Joined(1));
    assert_eq!(dummies.place("c"), Dummy::New(2));
    // The new dummy is the cell's fourth, and the next of its kind joins
    // it; the next new one skips the taken "dummy3".
    assert_eq!(dummies.place("c"), Dummy::Joined(3));
    assert_eq!(dummies.place("d"), Dummy::New(4));
    assert_eq!(dummies.place("e"), Dummy::New(5));
    assert_eq!(dummies.place("d"), Dummy::Joined(4));
}

/// A key that counts the comparisons that find it equal to another, as a
/// scan of the cell's dummies or instances would make one per item.
struct Counted<'a>(u64, &'a Cell<usize>);

impl PartialEq for Counted<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.1.set(self.1.get() + 1);
        self.0 == other.0
    }
}

impl Eq for Counted<'_> {}

impl Hash for Counted<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

/// A cell of 50,000 dummies and a subcell of 50,000, half of the cell's
/// kinds and half new; a cell of 50,000 instances that places 50,000 more;
/// and 50,000 sibling subcells moved in turn: a few comparisons an item,
/// where the Python's scans made more than a billion.
#[test]
fn a_wide_cells_dummies_and_names_are_found_by_their_hash() {
    const N: u64 = 50_000;
    let compared = Cell::new(0);
    let mut dummies = Dummies::new((0..N).map(|k| Counted(k, &compared)), HashSet::new());
    let mut new = 0;
    for k in N / 2..N + N / 2 {
        if let Dummy::New(_) = dummies.place(Counted(k, &compared)) {
            new += 1;
        }
    }
    assert_eq!(new, N / 2);
    // Each join compares its key once at least: the count counts.
    assert!(compared.get() >= (N / 2) as usize, "{}", compared.get());
    assert!(compared.get() < (4 * N) as usize, "{}", compared.get());
    compared.set(0);
    let mut names = Names::new((0..N).map(|k| Counted(k, &compared)));
    for k in 0..N {
        names.remove(&Counted(k, &compared));
        assert!(names.place(Counted(N + k, &compared)));
    }
    // Each removal compares its name once at least: the count counts.
    assert!(compared.get() >= N as usize, "{}", compared.get());
    assert!(compared.get() < (4 * N) as usize, "{}", compared.get());
    // 50,000 sibling subcells, each moved in turn: each found by its key,
    // where a scan of the instances before it would compare 1,250,025,000.
    compared.set(0);
    let mut slots = Slots::new((0..N).map(|k| Counted(k, &compared)));
    for k in 0..N {
        assert_eq!(slots.take(&Counted(k, &compared)), Some(k as usize));
    }
    assert!(compared.get() >= N as usize, "{}", compared.get());
    assert!(compared.get() < (4 * N) as usize, "{}", compared.get());
}
