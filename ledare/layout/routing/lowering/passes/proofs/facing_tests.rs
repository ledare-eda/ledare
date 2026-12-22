// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pairs that face each other are those that asking each shape paired,
//! and the rules are asked once of each two layers.

use std::cell::Cell;

use geometry::Rect;

use crate::testing::{COUNTS, Counts, Stream, boxed, tech};

use super::*;

/// [`facing`] as it asked the rules' space of each shape of the second:
/// the reference that it is held to.
fn facing_of_each_shape(
    tech: &Tech,
    first: &[Footprint],
    second: Option<&[Footprint]>,
) -> Result<Vec<(usize, usize)>, tech::Error> {
    let others = second.unwrap_or(first);
    let mut layers: BTreeSet<&str> = BTreeSet::new();
    layers.extend(first.iter().map(|f| f.layer.as_str()));
    layers.extend(others.iter().map(|f| f.layer.as_str()));
    let mut facing: HashMap<&str, Vec<usize>> = HashMap::new();
    for layer in layers {
        let mut found = Vec::new();
        for (i, f) in others.iter().enumerate() {
            if f.layer == layer || spacing::shapes_space(tech, layer, &f.layer)? != 0 {
                found.push(i);
            }
        }
        facing.insert(layer, found);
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

#[test]
fn facing_pairs_the_shapes_that_asking_each_shape_paired() {
    // Generated shapes on both PDKs, of their metals, cuts, a top plate
    // and its cut, the layers of one GDS layer, and now and then a layer
    // that the rules lack, alone and against a second set: the pairs are
    // the reference's. The rules refuse only the space of a layer that
    // they lack from itself, which neither asks.
    let mut stream = Stream(41);
    let mut paired = 0;
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        let layers: &[&str] = if pdk == "sky130A" {
            &[
                "m1", "m2", "m3", "m4", "via3", "capm", "capm_via", "poly", "li", "mcon",
            ]
        } else {
            &[
                "m1", "m2", "m3", "m4", "via3", "via4", "capm", "poly", "contact",
            ]
        };
        for case_number in 0..300 {
            let shapes = |n: usize, stream: &mut Stream| -> Vec<Footprint> {
                (0..n)
                    .map(|i| {
                        let layer = if stream.below(40) == 0 {
                            "nothing"
                        } else {
                            stream.pick(layers)
                        };
                        boxed(&format!("s{i}"), layer, "a", Rect::new(0, 0, 10, 10), &[])
                    })
                    .collect()
            };
            let first = shapes(stream.below(12), &mut stream);
            let second = shapes(stream.below(30), &mut stream);
            for given in [None, Some(&second[..])] {
                let found = facing(&tech, &first, given);
                assert_eq!(
                    found,
                    facing_of_each_shape(&tech, &first, given),
                    "{pdk} case {case_number}"
                );
                paired += found.map_or(0, |pairs| pairs.len());
            }
        }
    }
    assert!(paired > 5_000, "{paired}");
}

#[test]
fn facing_asks_the_rules_once_of_each_two_layers() {
    // 3 routing shapes, on m1, m2 and via1, against 3,000 drawn before
    // them, on m1, m2, m3, via1 and capm_via: the rules' space is asked of
    // each of the 5 layers of the pairs against each other of the 5 of the
    // shapes drawn before, 20 times, where it was asked 12,000 times, for
    // each of the 2,400 shapes of another layer than each.
    let tech = tech("sky130A");
    let layers = ["m1", "m2", "m3", "via1", "capm_via"];
    let first: Vec<Footprint> = layers[..2]
        .iter()
        .chain(&["via1"])
        .map(|&layer| boxed(layer, layer, "a", Rect::new(0, 0, 10, 10), &[]))
        .collect();
    let second: Vec<Footprint> = (0..3_000)
        .map(|i| {
            boxed(
                &format!("b{i}"),
                layers[i % 5],
                "b",
                Rect::new(0, 0, 10, 10),
                &[],
            )
        })
        .collect();
    COUNTS.with(|c| c.set(Counts::default()));
    let found = facing(&tech, &first, Some(&second));
    assert_eq!(COUNTS.with(Cell::get).spaces_between, 20);
    assert_eq!(found, facing_of_each_shape(&tech, &first, Some(&second)));
}
