// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::EnumValue;
use circuit_rust_proto::ledare::{intent, match_group, module};

use crate::testing::{NAME, package, parameters, pdk, program};
use crate::{Inputs, run};

/// The errors of `text`, on the fixtures' circuit whose pair, M1 and M2,
/// asks for a common centroid too.
fn refusals(text: &str) -> Vec<String> {
    let mut package = package();
    let top = package.top.clone();
    let module = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the top module");
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("the top module's netlist");
    };
    for intent in &mut netlist.intents {
        if let Some(intent::Kind::Match(group)) = &mut intent.kind {
            group
                .geometry
                .push(EnumValue::from(match_group::Geometry::COMMON_CENTROID));
        }
    }
    let inputs = Inputs::new(NAME, text.to_string(), parameters(), package, pdk()).expect("inputs");
    match run(&inputs) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.iter().map(|e| e.render(NAME, text)).collect(),
    }
}

/// The pair in two frames, each member over its own ground rail, the
/// frames aligned at their tops and apart by `between`.
fn frames(between: &str) -> String {
    program(&format!(
        "left = frame(\"left\", [row(\"a\", \"M1\", sd = \"up\"), rail(\"g1\", \"vss\")], gaps = \
         [exact_gap(\"a\", \"g1\", 600)])\n\
         right = frame(\"right\", [row(\"b\", \"M2\", sd = \"up\"), rail(\"g2\", \"vss\")], gaps = \
         [exact_gap(\"b\", \"g2\", 600)])\n\
         place_rows([left, right], gaps = [{between}], align = \"top\")\n"
    ))
}

#[test]
fn a_derived_gap_between_frames_that_part_a_centred_group_is_refused() {
    // As Stick's centroids_frames_derived.stk is refused, at the first
    // member's row.
    let found = refusals(&frames("least_gap(\"left\", \"right\", 0)"));
    let [refused] = &found[..] else {
        panic!("{found:?}");
    };
    assert!(
        refused.starts_with(
            "test.stk.star:2:27: M1/M2 stand on both sides of the gap between frames left and \
             right in unequal shares, and the lowering derives that gap, which could move the \
             members' centroids apart: state as numbers the gaps that move it (frames left to \
             right), or place each member's share of its places on each side of it alike"
        ),
        "{refused}"
    );
}

#[test]
fn a_pinned_gap_between_frames_holds_a_centred_group() {
    // As Stick's centroids_frames_pinned.stk is taken.
    let found = refusals(&frames("exact_gap(\"left\", \"right\", 2000)"));
    assert!(found.is_empty(), "{found:?}");
}
