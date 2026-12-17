// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use super::*;
use crate::testing::{error, top_level};

/// The words of a host's own, beside every host's (`p`, `value_in`) and
/// Starlark's: these, the rows' (rows.rs, frames.rs), the rows of cells'
/// (cells.rs), the routing's (routing.rs, images.rs, correspondences.rs),
/// the holds' (holds.rs) and the statements' (stating.rs), every one that a
/// script is given.
const WORDS: [&str; 57] = [
    "pdk",
    "rules",
    "matched_nets",
    "row",
    "rail",
    "resistors",
    "capacitors",
    "capacitor_units",
    "diodes",
    "least_gap",
    "exact_gap",
    "place_rows",
    "frame",
    "cells",
    "subcell",
    "left",
    "right",
    "contact_set",
    "meet",
    "line_up",
    "exclude_fill",
    "terminal",
    "contacts",
    "gate",
    "bound",
    "junction",
    "boundary",
    "via",
    "land",
    "segment",
    "access",
    "reach",
    "collect",
    "image",
    "correspondence",
    "export",
    "left_of",
    "above",
    "most_gap",
    "within",
    "rail_bound",
    "support",
    "top_to_bottom",
    "alike",
    "spacing",
    "min_width",
    "same_metal",
    "least_spaces",
    "least_widths",
    "no_end_pads",
    "clear",
    "shield",
    "allow_unrelated_conductors",
    "abut",
    "pins_at",
    "order",
    "side",
];

#[test]
fn a_script_is_given_every_hosts_words_and_the_layouts_alone() {
    let names = |words: fn(&mut GlobalsBuilder)| -> BTreeSet<String> {
        procedural_host::globals(words)
            .names()
            .map(|name| name.as_str().to_string())
            .collect()
    };
    let given = names(host_words);
    let shared = names(|_| {});
    let own: BTreeSet<String> = given.difference(&shared).cloned().collect();
    let expected: BTreeSet<String> = WORDS.iter().map(|w| w.to_string()).collect();
    assert_eq!(own, expected);
    assert!(shared.contains("p") && shared.contains("value_in"));
}

#[test]
fn the_reading_words_refuse_their_arguments_in_their_words() {
    for (script, message) in [
        (
            "rules(grid = 5)",
            "`rules` takes no `grid`: it takes no keywords",
        ),
        ("matched_nets(1)", "`net` is an int: a net's name, a str"),
        (
            "matched_nets(\"outp\", why = 1)",
            "`matched_nets` takes no `why`: it takes no keywords",
        ),
        (
            "rules().width(1)",
            "`layer` is an int: a layer's name, a str",
        ),
        (
            "rules().space(\"m1\", other = 2)",
            "`other` is an int: a layer's name, a str, or None for the layer's own",
        ),
        (
            "rules().enclosure(\"m1\", None)",
            "`other` is None: a layer's name, a str",
        ),
    ] {
        let shown = error(&top_level(script));
        let message_of = shown
            .split_once(": ")
            .map_or(shown.as_str(), |(_, message)| message);
        assert_eq!(message_of, message, "{script}");
    }
}

#[test]
fn an_int_is_one_within_64_bits() {
    assert_eq!(
        error(&top_level("rules().snap_up(\"7\")")),
        "test.stk.star:1:1: `nm` is a str: a length, an int of nm"
    );
    assert_eq!(
        error(&top_level("rules().snap_up(1180591620717411303424)")),
        "test.stk.star:1:1: `nm` is 1180591620717411303424, beyond the 64 bits that the host holds"
    );
}
