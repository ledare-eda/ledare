// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Mirror images in a symmetric layout: of devices
//! ([`images`]) and nets ([`mirror_map`]), from the rows of transistors.
//!
//! `mirror_map` maps each device of a mirrored row to its image (the device
//! at the mirrored place, or itself on the axis), checked to be of one
//! size, and each net to its image: the net that its terminals' images are
//! on. A net whose terminals mirror to more than one net (a current
//! mirror's gates, whose diode is on one side) has no image, and neither
//! have the nets it would mirror to. So a net with an image has one, and is
//! its image's image; a net on the axis, such as a tail's or the supply, is
//! its own image. Nets only in rows that aren't mirrored aren't in the map.
//!
//! Each map is in the order of a dict that Python fills as the Python
//! mirroring that this replaced did, which its callers may iterate.

use std::collections::BTreeSet;

use crate::checking::Devices;
use crate::declarations::{CellRow, InOrder, located};

/// Each mirrored device, its image and the number of the first row that
/// mirrors it, in a dict's order.
pub type Images = Vec<(String, (String, usize))>;

/// Each device's or net's image, in a dict's order.
pub type Map = Vec<(String, String)>;

/// Each device in a mirrored row of `rows`, its mirror image under the axis
/// (the device itself if it is on the axis), and the number among `rows`
/// of the first row that mirrors it, in the order that the rows first name
/// them. Halves of different lengths are an error, after the row's source,
/// not names left out; and so is a device mirrored to two.
pub fn images(rows: &[CellRow]) -> Result<Images, String> {
    let mut found: InOrder<String, (String, usize)> = InOrder::default();
    for (k, row) in rows.iter().enumerate() {
        let CellRow::Transistors(row) = row else {
            continue;
        };
        let Some(right) = &row.right else {
            continue;
        };
        if row.left.len() != right.len() {
            return Err(located(
                &row.source,
                &format!(
                    "the two sides of `|` must have as many names ({} and {})",
                    row.left.len(),
                    right.len()
                ),
            ));
        }
        for (a, b) in row.left.iter().zip(right.iter().rev()) {
            for (x, y) in [(a, b), (b, a)] {
                let (known, _) = found.setdefault(x.clone(), (y.clone(), k));
                if known != y {
                    return Err(located(
                        &row.source,
                        &format!("{x} is mirrored to both {known} and {y}"),
                    ));
                }
            }
        }
    }
    Ok(found.0)
}

/// The device images and the net images under the axis, from the mirrored
/// rows of the cell's `rows`; or the error of a device that isn't one of
/// `devices`, or of two mirror images that differ in size.
pub fn mirror_map(rows: &[CellRow], devices: &Devices) -> Result<(Map, Map), String> {
    let device_image: Map = images(rows)?
        .into_iter()
        .map(|(device, (image, _))| (device, image))
        .collect();
    if let Some((name, _)) = device_image
        .iter()
        .find(|(name, _)| !devices.contains_key(name))
    {
        return Err(format!("{name} is not a MOSFET of the schematic"));
    }
    let mut sorted: Vec<&(String, String)> = device_image.iter().collect();
    sorted.sort();
    let mut candidates: InOrder<&str, BTreeSet<&str>> = InOrder::default();
    for (a, b) in sorted {
        let (ma, mb) = (&devices[a], &devices[b]);
        let size = |m: &circuit_rust_proto::ledare::Mosfet| {
            (
                m.cell.clone(),
                m.finger_width_nm,
                m.length_nm,
                m.fingers,
                m.multiplier,
            )
        };
        if size(ma) != size(mb) {
            return Err(format!("{a} and {b} are mirror images but differ in size"));
        }
        for (x, y) in [
            (&ma.d, &mb.d),
            (&ma.g, &mb.g),
            (&ma.s, &mb.s),
            (&ma.b, &mb.b),
        ] {
            candidates
                .setdefault(x.as_str(), BTreeSet::new())
                .insert(y.as_str());
        }
    }
    // A net whose terminals mirror to more than one net (a current mirror's
    // gates, whose diode is on one side) has no image, and neither have the
    // nets it would mirror to: they are routed as they come.
    let mut lost: BTreeSet<&str> = candidates
        .0
        .iter()
        .filter(|(_, images)| images.len() > 1)
        .map(|(net, _)| *net)
        .collect();
    for net in lost.clone() {
        lost.extend(candidates.get(&net).into_iter().flatten().copied());
    }
    let net_image = candidates
        .0
        .iter()
        .filter(|(net, images)| !lost.contains(net) && images.is_disjoint(&lost))
        .map(|(net, images)| {
            let image = images.first().expect("a net's image");
            (net.to_string(), image.to_string())
        })
        .collect();
    Ok((device_image, net_image))
}

#[cfg(test)]
#[path = "mirroring_tests.rs"]
mod tests;
