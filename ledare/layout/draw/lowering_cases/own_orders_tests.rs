// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program made of own_orders_test.py's requests (rows_cases'
//! `own_orders`).

use lowering_cases::{drawn, first, result_of};
use rows_cases::own_orders::{LABELS, labelled};

/// The dogleg's order of its spine and R1, stated by the layout too, which
/// the open orders hold at its stated side: matched with the layout's
/// statement whatever its label, so that the lowering reports the same
/// orders, and draws the same, labelled or not (own_orders_test.py).
#[test]
fn a_label_changes_nothing_that_the_lowering_reports() {
    let found: Vec<_> = LABELS
        .into_iter()
        .map(|label| {
            let result = result_of(&first(labelled(label)));
            let drawn = drawn(&result);
            let orders: Vec<(i32, Vec<String>, String)> = drawn
                .orders
                .iter()
                .map(|o| (o.direction.to_i32(), o.items.clone(), o.name.clone()))
                .collect();
            (orders, drawn.shapes.clone())
        })
        .collect();
    assert!(!found[0].1.is_empty(), "the dogleg drawn");
    assert_eq!(found[0], found[1]);
}
