// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a resolved strap's landings.

use crate::*;

/// A strap of `joins`, each an item, a rail `Id(0)` or a column's via
/// `Id(1)`, brackets an item of several or none.
fn strap_of(joins: Vec<variant::Item<variant::StrapJoin>>) -> variant::Strap {
    variant::Strap {
        net: "vss".to_string(),
        joins,
        layer: "m2".to_string(),
        width: None,
        layer_written: true,
        range: Span::default(),
    }
}

#[test]
fn a_landing_takes_the_end_where_the_straps_other_joins_stand_brackets_aside() {
    use variant::{Half, Id, Item, Landing, StrapJoin};
    let landing = || Landing {
        rail: Id(0),
        cuts: None,
        range: Span::default(),
    };
    let rail = || Item::One(StrapJoin::Rail(landing()));
    let column = || Item::One(StrapJoin::Via(Id(1)));
    // First, with joins after it: its right end; last: its left.
    assert_eq!(
        strap_of(vec![rail(), column()]).landing_end(0),
        Some(Half::Right)
    );
    assert_eq!(
        strap_of(vec![column(), rail()]).landing_end(1),
        Some(Half::Left)
    );
    // An empty bracket counts as no join, so the rail is the first.
    let empty = strap_of(vec![Item::Group(Vec::new()), rail(), column()]);
    assert_eq!(empty.landing_end(0), Some(Half::Right));
    // A rail in brackets alone is a join as any other.
    let grouped = strap_of(vec![
        Item::Group(vec![StrapJoin::Rail(landing())]),
        column(),
    ]);
    assert_eq!(grouped.landing_end(0), Some(Half::Right));
    // Joins on both sides, or none: no end.
    assert_eq!(
        strap_of(vec![column(), rail(), column()]).landing_end(1),
        None
    );
    assert_eq!(strap_of(vec![rail()]).landing_end(0), None);
}
