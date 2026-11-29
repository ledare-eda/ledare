// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The statements stated and the steps of finding one: as layout.py's list
//! and its `in`, which compared each stated one in its order up to the
//! first equal.

use super::*;

fn key(rows: &str) -> Option<StatementKey> {
    Some(StatementKey {
        kind: Kind::Cleared,
        values: vec![Some(Key::Tuple(vec![Key::Str(rows.into())]))],
    })
}

fn stated(keys: &[Option<StatementKey>]) -> Statements<usize> {
    let mut found = Statements::default();
    for (object, key) in keys.iter().enumerate() {
        found.push(Record {
            object,
            key: key.clone(),
        });
    }
    found
}

fn objects(records: &[Record<usize>]) -> Vec<usize> {
    records.iter().map(|r| r.object).collect()
}

/// The steps of a search from the start: each place to compare, then the
/// equal place or the end.
fn steps(found: &Statements<usize>, key: Option<&StatementKey>) -> Vec<Next> {
    let mut taken = Vec::new();
    let mut from = 0;
    loop {
        let next = found.next(key, from);
        taken.push(next);
        match next {
            Next::Compare(place) => from = place + 1,
            Next::Equal(_) | Next::End => return taken,
        }
    }
}

/// A keyed statement's search ends at the first stated of its key, past
/// the keyless before it, which it compares in their order; of no stated
/// of its key, every keyless. A keyless statement's compares every one.
#[test]
fn a_search_steps_as_pythons_in_compared() {
    let found = stated(&[key("a"), None, key("b"), None, key("a"), None]);
    assert_eq!(steps(&found, key("a").as_ref()), [Next::Equal(0)]);
    assert_eq!(
        steps(&found, key("b").as_ref()),
        [Next::Compare(1), Next::Equal(2)]
    );
    assert_eq!(
        steps(&found, key("c").as_ref()),
        [
            Next::Compare(1),
            Next::Compare(3),
            Next::Compare(5),
            Next::End
        ]
    );
    let mut every: Vec<Next> = (0..6).map(Next::Compare).collect();
    every.push(Next::End);
    assert_eq!(steps(&found, None), every);
}

/// A search reads the statements as they stand at each step, as Python's
/// `in` read the list: one stated while a comparison runs is found at its
/// place, and a search from past the last ends.
#[test]
fn a_search_reads_the_statements_at_each_step() {
    let mut found = stated(&[None, None]);
    assert_eq!(found.next(key("a").as_ref(), 1), Next::Compare(1));
    found.push(Record {
        object: 2,
        key: key("a"),
    });
    assert_eq!(found.next(key("a").as_ref(), 2), Next::Equal(2));
    assert_eq!(found.next(None, 3), Next::End);
}

/// Taking statements back leaves those before, and their places: a key
/// stated again is found at its first place left, and a keyless one's
/// search compares those left.
#[test]
fn taken_back_statements_leave_those_before() {
    let mut found = stated(&[key("a"), None, key("a"), None, key("b")]);
    assert_eq!(objects(&found.truncate(2)), [2, 3, 4]);
    assert_eq!(objects(found.records()), [0, 1]);
    assert_eq!(
        steps(&found, key("b").as_ref()),
        [Next::Compare(1), Next::End]
    );
    assert_eq!(steps(&found, key("a").as_ref()), [Next::Equal(0)]);
    assert_eq!(objects(&found.clear()), [0, 1]);
    assert!(found.is_empty());
}

/// 10,000 statements of distinct keys: finding each again compares none,
/// its first of its key ending the search, where Python's `in` compared
/// every one before it, 50,000,000 in all, each step a few entries of the
/// indexes; with 10,000 keyless statements stated after them, still none,
/// where gathering every keyless one before the hit compared all
/// 100,000,000. A keyless statement compares every one, as Python's did.
#[test]
fn a_keyed_search_compares_none() {
    let n = 10_000;
    let keys: Vec<Option<StatementKey>> = (0..n).map(|i| key(&format!("r{i}"))).collect();
    let mut found = stated(&keys);
    COMPARED.with(|compared| compared.set(0));
    VISITED.with(|visited| visited.set(0));
    for (place, key) in keys.iter().enumerate() {
        assert_eq!(steps(&found, key.as_ref()), [Next::Equal(place)]);
    }
    assert_eq!(COMPARED.with(std::cell::Cell::get), 0);
    assert!(VISITED.with(std::cell::Cell::get) <= 4 * n);
    for _ in 0..n {
        found.push(Record {
            object: 0,
            key: None,
        });
    }
    for (place, key) in keys.iter().enumerate() {
        assert_eq!(steps(&found, key.as_ref()), [Next::Equal(place)]);
    }
    assert_eq!(COMPARED.with(std::cell::Cell::get), 0);
    assert_eq!(steps(&found, None).len(), 2 * n + 1);
    assert_eq!(COMPARED.with(std::cell::Cell::get), 2 * n);
}

/// 10,000 keyless statements, the first stated again 10,000 times: each
/// search's first step gives the first stated, which equals it, one place
/// a search, where gathering every keyless one before comparing gave each
/// search all 10,000, 100,000,000 in all (!1218's re-check).
#[test]
fn an_early_hit_takes_one_step() {
    let n = 10_000;
    let found = stated(&vec![None; n]);
    COMPARED.with(|compared| compared.set(0));
    for _ in 0..n {
        assert_eq!(found.next(None, 0), Next::Compare(0));
    }
    assert_eq!(COMPARED.with(std::cell::Cell::get), n);
}

/// Taking back 10,000 keyless statements, and 10,000 of one key, visits
/// one entry of the indexes each, the last, which it pops, where scanning
/// the list for each visited 50,005,000.
#[test]
fn taking_back_visits_one_entry_each() {
    let n = 10_000;
    for one in [None, key("same")] {
        let mut found = stated(&vec![one.clone(); n]);
        VISITED.with(|visited| visited.set(0));
        assert_eq!(found.truncate(0).len(), n);
        assert_eq!(VISITED.with(std::cell::Cell::get), n, "{one:?}");
        assert_eq!(steps(&found, None), [Next::End]);
    }
}

/// Values by name keep the order in which each name was first given, as a
/// Python dict: a name given again keeps its place, its value replaced.
#[test]
fn named_values_keep_a_dicts_order() {
    let mut named: Named<i64> = [("b".to_string(), 1), ("a".to_string(), 2)]
        .into_iter()
        .collect();
    named.insert("b".into(), 3);
    named.insert("c".into(), 4);
    assert_eq!(
        named.entries(),
        [("b".into(), 3), ("a".into(), 2), ("c".into(), 4)]
    );
    assert_eq!(named.get("a"), Some(&2));
    assert_eq!(named.get("d"), None);
}

/// The edges by name, and only the four.
#[test]
fn edges_by_name() {
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        assert_eq!(Edge::named(edge.name()), Some(edge));
    }
    assert_eq!(Edge::named("Top"), None);
}

/// Fingers add up by device in the order first drawn, refused past 64
/// bits with nothing changed; what a lowering brought adds after what came
/// before, a cut's later reason replacing one before, each via once.
#[test]
fn what_is_drawn_and_brought_adds_up() {
    let mut own: Own<usize> = Own::default();
    own.add_drawn("M2".into(), 2).expect("within 64 bits");
    own.add_drawn("M1".into(), 1).expect("within 64 bits");
    own.add_drawn("M2".into(), 3).expect("within 64 bits");
    assert_eq!(own.drawn.entries(), [("M2".into(), 5), ("M1".into(), 1)]);
    assert_eq!(own.add_drawn("M1".into(), i64::MAX), Err(Past64Bits));
    assert_eq!(own.drawn.get("M1"), Some(&1));
    for (why, object) in [("no room", 1), ("matched", 2)] {
        own.took_wires(vec![object], vec![]);
        own.took_cuts(vec![("g".into(), why.into())]);
        own.count_lowering().expect("a lowering");
        own.vias_found.insert("v1".into());
        own.named_cuts.push(object);
        own.reserve_pad(Rect::new(0, 0, 1, 1));
    }
    assert_eq!(own.lowerings, 2);
    assert_eq!(own.cuts_kept.entries(), [("g".into(), "matched".into())]);
    assert_eq!(own.vias_found.iter().collect::<Vec<_>>(), ["v1"]);
    assert_eq!(own.named_cuts, [1, 2]);
    assert_eq!(own.objects().count(), 4);
    assert_eq!(own.reserved_pads.len(), 2);
}

/// A message held as its caller gave it and as its bytes, decoded into its
/// Rust type as the drawing program reads it; the rows as placed with the
/// placement's result message's bytes, or none; and a copy of either
/// sharing the bytes.
#[test]
fn the_rows_hold_their_messages_as_bytes_the_program_decodes() {
    use buffa::Message;
    use circuit_rust_proto::ledare::Mosfet;
    use placement_rust_proto::ledare::rows::{Meet, Placed};
    let mosfet = Mosfet {
        finger_width_nm: 400,
        length_nm: 180,
        ..Mosfet::default()
    };
    let held: Held<usize, Mosfet> = Held::new(1, mosfet.encode_to_vec());
    assert_eq!(held.decoded().expect("decodes"), mosfet);
    let copied = held.clone();
    assert!(Arc::ptr_eq(&copied.bytes, &held.bytes));
    let broken: Held<usize, Meet> = Held::new(2, vec![0xff]);
    assert!(broken.decoded().is_err());
    let placed = Placed {
        description: "rows".into(),
        ..Placed::default()
    };
    let native = Native {
        rows: 3,
        placed: Some(placed.encode_to_vec().into()),
    };
    assert_eq!(native.placed().map(|p| p.expect("decodes")), Some(placed));
    let copied = native.clone();
    assert!(Arc::ptr_eq(
        copied.placed.as_ref().expect("bytes"),
        native.placed.as_ref().expect("bytes")
    ));
    assert!(
        Native {
            rows: 0,
            placed: None
        }
        .placed()
        .is_none()
    );
}

/// Every object of the caller's that the rows hold, each field's its own,
/// for the collector: the rows, each kind of message, the instances and
/// the cells placed (Sol's review of !1266: a field left out of `objects`
/// would hide its cycles).
#[test]
fn the_rows_give_every_object_that_they_hold() {
    let mut rows: Rows<usize> = Rows {
        native: Some(Native {
            rows: 1,
            placed: None,
        }),
        ..Rows::default()
    };
    rows.dummies.push(Held::new(2, vec![]));
    rows.libraries.push(Held::new(3, vec![]));
    rows.modules.push(Held::new(4, vec![]));
    rows.subcells.push(Held::new(5, vec![]));
    rows.meets.push(Held::new(6, vec![]));
    rows.candidate_meets.push(Held::new(7, vec![]));
    rows.fill_groups.push(Held::new(8, vec![]));
    rows.candidate_fill_groups.push(Held::new(9, vec![]));
    assert_eq!(rows.instances.insert("X1".into(), 10), None);
    rows.row_cells.push(11);
    let mut objects: Vec<usize> = rows.objects().copied().collect();
    objects.sort_unstable();
    assert_eq!(objects, (1..=11).collect::<Vec<_>>());
    // A name given again replaces its value, which its caller drops.
    assert_eq!(rows.instances.insert("X1".into(), 12), Some(10));
}
