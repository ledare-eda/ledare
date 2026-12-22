// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pairs of shapes that the separation proof keeps apart (`facing`), and
//! what tells whose layers face each other: footprints by layer (`ByLayer`),
//! and two layers of one GDS layer (`same_gds`).

use std::collections::{BTreeSet, HashMap};

use placing::Footprint;
use tech::Tech;

#[cfg(test)]
use super::testing;

/// The pairs of shapes that the separation proof keeps apart, in the
/// order that it is asked them in, by their places (`facing`): of `first`
/// alone, each with those after it, as `itertools.combinations` pairs them;
/// or, given `second`, each of `first` with each of `second`. Only those on
/// one layer, or on two that the rules keep a space between, a MIM top
/// plate's from a cut on its plate cut's GDS layer too
/// (`spacing::shapes_space`), which is asked once of each two layers, in
/// the order of the first shape of the second on its layer, so that a
/// refusal is the one that asking it of each shape met first: the shapes
/// drawn before the routing, of a layout that places blocks, are many, on
/// few layers.
pub fn facing(
    tech: &Tech,
    first: &[Footprint],
    second: Option<&[Footprint]>,
) -> Result<Vec<(usize, usize)>, tech::Error> {
    let others = second.unwrap_or(first);
    let mut layers: BTreeSet<&str> = BTreeSet::new();
    layers.extend(first.iter().map(|f| f.layer.as_str()));
    layers.extend(others.iter().map(|f| f.layer.as_str()));
    let layered = ByLayer::of(others);
    let mut facing: HashMap<&str, Vec<usize>> = HashMap::new();
    for layer in layers {
        let mut kept = Vec::new();
        for (l, &other) in layered.names.iter().enumerate() {
            let faces = other == layer || {
                #[cfg(test)]
                testing::count(|c| c.spaces_between += 1);
                spacing::shapes_space(tech, layer, other)? != 0
            };
            if faces {
                kept.push(l);
            }
        }
        facing.insert(layer, layered.on(&kept).into_owned());
    }
    let mut pairs = Vec::new();
    for (i, a) in first.iter().enumerate() {
        let found = &facing[a.layer.as_str()];
        let start = if second.is_none() {
            found.partition_point(|&j| j <= i)
        } else {
            0
        };
        pairs.extend(found[start..].iter().map(|&j| (i, j)));
    }
    Ok(pairs)
}

/// Whether `a` and `b` are layers of one GDS layer, which the decks can't
/// tell apart, as sky130A's via3 and a top plate's cut, `capm_via`; never
/// where the descriptor gives either none.
pub fn same_gds(tech: &Tech, a: &str, b: &str) -> bool {
    let gds = |name: &str| {
        tech.pdk()
            .layout
            .layers
            .iter()
            .find(|l| l.name == name)
            .and_then(|l| l.gds.as_option())
            .map(|g| (g.layer, g.datatype))
    };
    gds(a).is_some() && gds(a) == gds(b)
}

/// Footprints by layer (`ByLayer`): each layer that one of them is on, in
/// the order of the first on it (`names`), the place of each footprint's
/// layer there (`of`), and the footprints on each, by their places in turn
/// (`on`). A reading of objects or of the shapes drawn before the routing
/// against the routing's shapes reads only those on the layers that it asks
/// of, in their order, where most ask of few.
pub struct ByLayer<'a> {
    pub names: Vec<&'a str>,
    pub of: Vec<usize>,
    each: Vec<Vec<usize>>,
}

impl<'a> ByLayer<'a> {
    /// `footprints` by layer.
    pub fn of(footprints: &'a [Footprint]) -> ByLayer<'a> {
        let mut places: HashMap<&str, usize> = HashMap::new();
        let mut layered = ByLayer {
            names: Vec::new(),
            of: Vec::with_capacity(footprints.len()),
            each: Vec::new(),
        };
        for (i, f) in footprints.iter().enumerate() {
            let l = *places.entry(f.layer.as_str()).or_insert_with(|| {
                layered.names.push(&f.layer);
                layered.each.push(Vec::new());
                layered.names.len() - 1
            });
            layered.of.push(l);
            layered.each[l].push(i);
        }
        layered
    }

    /// The places of the footprints on the layers at `layers`, each layer
    /// given once, in the footprints' order.
    pub fn on(&self, layers: &[usize]) -> std::borrow::Cow<'_, [usize]> {
        match layers {
            [] => std::borrow::Cow::Borrowed(&[]),
            [l] => std::borrow::Cow::Borrowed(&self.each[*l]),
            _ => {
                let mut on: Vec<usize> = layers
                    .iter()
                    .flat_map(|&l| self.each[l].iter().copied())
                    .collect();
                on.sort_unstable();
                std::borrow::Cow::Owned(on)
            }
        }
    }
}

#[cfg(test)]
#[path = "facing_tests.rs"]
mod tests;
