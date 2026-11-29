// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_kind_is_named_by_its_word_and_no_other() {
    // Each kind's word, as graph.proto names a node's kind and placed.proto
    // a row's object's role, written out: each kind gives its word, and each
    // word its kind, so that two kinds' words swapped, or a word read as
    // another kind, shows; a client's word ("wire", "track") and the empty
    // word name none.
    let table = [
        (ItemKind::Pin, "pin"),
        (ItemKind::Junction, "junction"),
        (ItemKind::Via, "via"),
        (ItemKind::Boundary, "boundary"),
        (ItemKind::Segment, "segment"),
        (ItemKind::Bound, "bound"),
        (ItemKind::Rail, "rail"),
        (ItemKind::Metal, "metal"),
        (ItemKind::Support, "support"),
        (ItemKind::Object, "object"),
    ];
    for (kind, word) in table {
        assert_eq!(kind.name(), word, "{kind:?}");
        assert_eq!(ItemKind::named(word), Some(kind), "{word}");
    }
    for word in ["wire", "track", ""] {
        assert_eq!(ItemKind::named(word), None, "{word:?}");
    }
    // `ALL` is every kind, in the kinds' order, the order in which a group
    // names them: the table's.
    assert_eq!(ItemKind::ALL, table.map(|(kind, _)| kind));
    assert!(ItemKind::ALL.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn pairs_group_by_their_kinds_either_way_round_the_most_pairs_first() {
    // Five pairs: a via and a pin each way round, of 2 relations each; a
    // segment and a row's metal each way round, of 2 and 3; and a segment
    // and a row's rail, of 3. Grouped by their kinds either way round, in
    // the kinds' order (pin before via, segment before metal):
    // - pin and via: 2 pairs, 2 + 2 = 4 relations;
    // - segment and metal: 2 pairs, 2 + 3 = 5 relations;
    // - segment and rail: 1 pair, 3 relations.
    // The most pairs first, two groups of two in their kinds' order, pin
    // and via before segment and metal, then segment and rail. A grouping
    // by the kinds as given makes two groups of one pair each of the first
    // two; an order by the kinds alone puts segment and rail before
    // segment and metal (rail before metal); one that breaks ties by the
    // relations puts segment and metal (5) before pin and via (4); and
    // relations counted as pairs give 2, 2 and 1.
    let pairs = [
        (ItemKind::Via, ItemKind::Pin, 2),
        (ItemKind::Segment, ItemKind::Rail, 3),
        (ItemKind::Segment, ItemKind::Metal, 2),
        (ItemKind::Pin, ItemKind::Via, 2),
        (ItemKind::Metal, ItemKind::Segment, 3),
    ];
    let group = |first, second, pairs, relations| OrderKinds {
        first,
        second,
        pairs,
        relations,
    };
    assert_eq!(
        order_kinds(&pairs),
        [
            group(ItemKind::Pin, ItemKind::Via, 2, 4),
            group(ItemKind::Segment, ItemKind::Metal, 2, 5),
            group(ItemKind::Segment, ItemKind::Rail, 1, 3),
        ]
    );
    // Two items of one kind are one group of that kind twice.
    assert_eq!(
        order_kinds(&[(ItemKind::Segment, ItemKind::Segment, 2)]),
        [group(ItemKind::Segment, ItemKind::Segment, 1, 2)]
    );
    assert!(order_kinds(&[]).is_empty());
}
