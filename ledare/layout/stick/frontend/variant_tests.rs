// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a resolved strap's landings.

use crate::*;
use std::collections::BTreeMap;

/// A strap of `joins`, each an item, a rail `Id(0)` or a column's via
/// `Id(1)`, an `among`'s an item of several.
fn strap_of(joins: Vec<variant::Item<variant::StrapJoin>>) -> variant::Strap {
    variant::Strap {
        net: "vss".to_string(),
        joins,
        stated: Vec::new(),
        sides: BTreeMap::new(),
        layer: "m2".to_string(),
        width: None,
        layer_written: true,
        range: Span::default(),
    }
}

#[test]
fn a_landing_takes_the_end_where_the_straps_other_joins_stand() {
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
    // A group's joins count one by one.
    let grouped = strap_of(vec![
        Item::Group(vec![StrapJoin::Via(Id(1)), StrapJoin::Via(Id(2))]),
        rail(),
    ]);
    assert_eq!(grouped.landing_end(2), Some(Half::Left));
    // Joins on both sides, or none: no end.
    assert_eq!(
        strap_of(vec![column(), rail(), column()]).landing_end(1),
        None
    );
    assert_eq!(strap_of(vec![rail()]).landing_end(0), None);
}
