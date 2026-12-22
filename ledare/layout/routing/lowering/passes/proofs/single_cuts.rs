// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The final check of the connections by one cut that a drawing makes
//! against those that its solve counted (`check_single_cuts`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Node;
use request::Request;
use results::{Drawn, Way};
use shapes::Shape;
use tech::Tech;

/// A Fault's text, the lowering's own, where the connections by one cut
/// that `drawn` makes aren't those that its solve counted, but at the vias
/// that a statement of single cuts names (`stated`) or on its nets
/// (`check_single_cuts`): one of a via's that is none of `targets`, whose
/// cuts the solve chose, and so went unchosen; one at a via whose room the
/// solve chose two cuts for; or none at a cut of a via's of `targets` whose
/// room it chose one cut for, which it counted; each via's room as the
/// drawing reports it (`Choices::ways`). `request` is the one that `drawn`
/// drew on, whose shapes stand where it drew.
pub fn check_single_cuts(
    request: &Request,
    tech: &Tech,
    drawn: &Drawn,
    nodes: &Ordered<String, Node>,
    targets: &Ordered<String, BTreeSet<String>>,
    stated: &BTreeSet<String>,
) -> Result<(), String> {
    let found = targets_drawn(
        tech,
        &request.placed.shapes,
        &drawn.shapes,
        nodes,
        &statements::single_nets(&request.stated),
    );
    let chosen = drawn.choices.ways();
    let joined = |cuts: &BTreeSet<String>| {
        let names: Vec<&str> = cuts.iter().map(String::as_str).collect();
        names.join(", ")
    };
    let mut wrong: Vec<String> = found
        .iter()
        .filter(|(v, _)| !targets.contains_key(v.as_str()) && !stated.contains(v.as_str()))
        .map(|(v, cuts)| {
            format!(
                "{v} ({}), which the single-cut pass didn't give",
                joined(cuts)
            )
        })
        .collect();
    wrong.sort();
    let mut sorted: Vec<(&String, &BTreeSet<String>)> = targets.iter().collect();
    sorted.sort();
    let none = BTreeSet::new();
    for (v, cuts) in sorted {
        let one = chosen.get(v.as_str()).is_none_or(|way| *way == Way::One);
        let counted = if one { cuts } else { &none };
        let drew = found.get(v.as_str()).unwrap_or(&none);
        if drew.difference(counted).next().is_some() {
            let or_none = |cuts: &BTreeSet<String>| {
                if cuts.is_empty() {
                    "none".to_string()
                } else {
                    joined(cuts)
                }
            };
            wrong.push(format!(
                "{v}: the solve counted {} by one cut, the drawing makes {}",
                or_none(counted),
                or_none(drew)
            ));
        }
    }
    if wrong.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{}: the connections by one cut that the lowering drew aren't those that its solve \
         counted, a fault of the lowering: {}",
        request.circuit.name,
        wrong.join("; ")
    ))
}

/// The vias whose cut, of a cut layer, a connection has alone in a
/// lowering's drawing (`routed`, each shape with its owner), with what was
/// drawn before it (`base`), by name, each with those cut layers, but on
/// the nets of `single`. A connection is read as the redundant cuts' check
/// reads one (`cut_connections::connections`).
fn targets_drawn(
    tech: &Tech,
    base: &[Shape],
    routed: &[(String, Shape)],
    nodes: &Ordered<String, Node>,
    single: &BTreeSet<String>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut by_layer: Ordered<String, Vec<&Shape>> = Ordered::new();
    for shape in base.iter().chain(routed.iter().map(|(_, s)| s)) {
        by_layer
            .setdefault(shape.layer.clone(), Vec::new)
            .push(shape);
    }
    // Of two vias' cuts at one place, the later's owner.
    let mut owners: HashMap<(&str, Rect), &str> = HashMap::new();
    for (owner, shape) in routed {
        if matches!(
            nodes.get(owner.as_str()).and_then(|n| n.kind.as_ref()),
            Some(Kind::Via(_))
        ) {
            owners.insert((shape.layer.as_str(), shape.rect), owner);
        }
    }
    let of = |layer: &str| -> Vec<&Shape> { by_layer.get(layer).cloned().unwrap_or_default() };
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for cut in &tech.pdk().layout.cuts {
        let drawn = of(&cut.name);
        if !drawn
            .iter()
            .any(|s| owners.contains_key(&(s.layer.as_str(), s.rect)))
        {
            continue;
        }
        // Each layer below once, at its first place in the cut's list.
        let mut below: Vec<&str> = Vec::new();
        for layer in &cut.below {
            if !below.contains(&layer.as_str()) {
                below.push(layer);
            }
        }
        let lows: Vec<(&str, Vec<(Rect, &str)>)> = below
            .iter()
            .map(|&layer| {
                let shapes = of(layer).iter().map(|s| (s.rect, s.net.as_str())).collect();
                (layer, shapes)
            })
            .collect();
        let lows: Vec<(&str, &[(Rect, &str)])> = lows
            .iter()
            .map(|(layer, shapes)| (*layer, shapes.as_slice()))
            .collect();
        let highs: Vec<(Rect, &str)> = of(&cut.above)
            .iter()
            .map(|s| (s.rect, s.net.as_str()))
            .collect();
        let rects: Vec<Rect> = drawn.iter().map(|s| s.rect).collect();
        for (_, members) in cut_connections::connections(&rects, &lows, &highs) {
            let [member] = members[..] else {
                continue;
            };
            let shape = drawn[member];
            let Some(via) = owners.get(&(shape.layer.as_str(), shape.rect)) else {
                continue;
            };
            if single.contains(&shape.net) {
                continue;
            }
            found
                .entry(via.to_string())
                .or_default()
                .insert(cut.name.clone());
        }
    }
    found
}

#[cfg(test)]
#[path = "single_cuts_tests.rs"]
mod tests;
