// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A placement moved, and frames' placements side by side as one.

use std::collections::BTreeSet;

use devices::Rect;
use ledare_literals::quoted;
use placed::{Align, Gap};
use python_format::{format_g, true_divide};

use super::finish::described;
use super::frames::envelope;
use super::records::sorted_records;
use super::transistor_rows::gathered;
use super::{
    Bridge, ByName, ByShape, CellPlacement, CellShape, Contact, Frame, PlacedFrame, Placement,
    Placing, Row, StatedGap, moved, moved_sized, moved_units,
};
use crate::instances as cells;
use crate::text::tuple;

/// `native`, every shape, contact, pin and bound moved by `dx` across and
/// `dy` up, each row's offset `dy` higher (native.py's `_shifted`).
pub(super) fn shifted(native: &Placement, dx: i64, dy: i64) -> Placement {
    let shift = geometry::Transform {
        x: dx,
        y: dy,
        rotation: 0,
        mirror: false,
    };
    // A contact moved, its shape and its region, as `_shifted`'s own.
    let contact = |c: &Contact, dx: i64, dy: i64| Contact {
        shape: moved(&c.shape, dx, dy),
        region: c.region.moved(dx, dy),
        site_region: c.site_region.as_ref().map(|r| {
            r.transform(&shift)
                .expect("shifted contact site region within 64-bit nm")
        }),
        site_designated_rect: c.site_designated_rect.map(|r| r.moved(dx, dy)),
        ..c.clone()
    };
    let rows = native
        .rows
        .iter()
        .map(|r| Row {
            active: r.active.moved(dx, dy),
            envelope: r.envelope.moved(dx, dy),
            contacts: r.contacts.iter().map(|c| contact(c, dx, dy)).collect(),
            rail: r.rail.as_ref().map(|c| contact(c, dx, dy)),
            offset: r.offset + dy,
            tap_distance: r.tap_distance.as_ref().map(|t| t.moved(dx, dy)),
            placements: r
                .placements
                .iter()
                .map(|p| CellPlacement {
                    transform: p.transform.moved(dx, dy),
                    ..p.clone()
                })
                .collect(),
            placed_instances: r
                .placed_instances
                .iter()
                .map(|inst| inst.moved(dx, dy))
                .collect(),
            subcell_twice_axis_y: r.subcell_twice_axis_y.map(|t| t + 2 * dy),
            ..r.clone()
        })
        .collect();
    let mut pins = ByName::default();
    for (n, s) in &native.pins.entries {
        pins.insert(n, moved(s, dx, dy));
    }
    let mut objects = ByName::default();
    for (n, r) in &native.objects.entries {
        objects.insert(n, r.moved(dx, dy));
    }
    let mut object_cells = ByName::default();
    for (n, cells) in &native.object_cells.entries {
        let moved_cells: Vec<(String, Rect)> = cells
            .iter()
            .map(|(instance, r)| (instance.clone(), r.moved(dx, dy)))
            .collect();
        object_cells.insert(n, moved_cells);
    }
    let by = |r: &Rect| r.moved(dx, dy);
    Placement {
        rows,
        shapes: native.shapes.iter().map(|s| moved(s, dx, dy)).collect(),
        pins,
        objects,
        object_cells,
        matched_groups: cells::matched_moved(&native.matched_groups, &by),
        placed_channels: cells::channels_moved(&native.placed_channels, &by),
        owners: native.owners.mapped(|s| moved(s, dx, dy)),
        rings: native.rings.iter().map(|r| r.moved(dx, dy)).collect(),
        edges: native.edges.mapped(|s| moved(s, dx, dy)),
        viewed: native.viewed.mapped(|s| moved(s, dx, dy)),
        sized: moved_sized(&native.sized, dx, dy),
        units: moved_units(&native.units, dx, dy),
        finger_units: moved_units(&native.finger_units, dx, dy),
        head_cuts: (native.head_cuts.iter())
            .map(|(name, cut)| (name.clone(), moved(cut, dx, dy)))
            .collect(),
        cell_shapes: native
            .cell_shapes
            .iter()
            .map(|c| CellShape {
                shape: moved(&c.shape, dx, dy),
                ..c.clone()
            })
            .collect(),
        ..native.clone()
    }
}

/// The frames `placed` side by side, moved right by `offsets`, as one
/// placement (native.py's `_merged`), each frame with the fill exclusions
/// that it holds, `bridges`.
pub(super) fn merged(
    frames: &[Frame],
    placed: Vec<Placement>,
    bridges: Vec<Vec<Bridge>>,
    offsets: &[i64],
    stated: &[StatedGap],
    align: Align,
    rail_widths: &[(String, String)],
) -> Placing<Placement> {
    let gaps: Vec<Gap> = stated.iter().map(|g| g.gap().expect("a gap")).collect();
    let mut fingers: ByName<i64> = ByName::default();
    let mut pins = ByName::default();
    let mut objects = ByName::default();
    let mut object_layers = ByName::default();
    let mut anchors = ByName::default();
    let mut owners = ByShape::default();
    let mut strips = ByName::default();
    let mut plates = ByName::default();
    let mut diodes = ByName::default();
    let mut object_spaces = ByName::default();
    let mut object_net_spaces = ByName::default();
    let mut object_crosses = ByName::default();
    let mut object_cells = ByName::default();
    let mut no_layers = BTreeSet::new();
    let mut edges = ByShape::default();
    let mut viewed = ByShape::default();
    let mut dummies = Vec::new();
    let mut matched_groups = Vec::new();
    let mut placed_channels = Vec::new();
    for native in &placed {
        no_layers.extend(native.no_layers.iter().cloned());
        matched_groups.extend(native.matched_groups.iter().cloned());
        placed_channels.extend(native.placed_channels.iter().cloned());
        for (device, count) in &native.fingers.entries {
            let had = fingers.get(device).copied().unwrap_or(0);
            fingers.insert(device, had + count);
        }
        pins.update(&native.pins);
        objects.update(&native.objects);
        object_layers.update(&native.object_layers);
        anchors.update(&native.anchors);
        owners.update(&native.owners);
        strips.update(&native.strips);
        plates.update(&native.plates);
        diodes.update(&native.diodes);
        object_spaces.update(&native.object_spaces);
        object_net_spaces.update(&native.object_net_spaces);
        object_crosses.update(&native.object_crosses);
        object_cells.update(&native.object_cells);
        edges.update(&native.edges);
        viewed.update(&native.viewed);
        dummies.extend(native.dummies.iter().cloned());
    }
    let mut between = Vec::new();
    for pair in placed.windows(2) {
        between.push((envelope(&pair[1].rows)?.x0 - envelope(&pair[0].rows)?.x1).to_string());
    }
    let place = match &align {
        Align::Top => "their top rows' tops".to_string(),
        Align::Bottom => "their bottom rows' bottoms".to_string(),
        Align::Named(names) => {
            let all_rails = names.iter().zip(&placed).all(|(name, native)| {
                native
                    .rows
                    .iter()
                    .find(|r| r.name == *name)
                    .is_some_and(|r| r.rail.is_some())
            });
            if all_rails {
                format!("the middles of rows {}'s rails", names.join(", "))
            } else {
                format!("the horizontal axes of rows {}", names.join(", "))
            }
        }
        Align::Links(links) => {
            let parts: Vec<String> = links
                .iter()
                .map(|link| {
                    format!(
                        "{}:{} to {}:{}",
                        frames[link.frame].name,
                        link.row,
                        frames[link.reference].name,
                        link.ref_row
                    )
                })
                .collect();
            format!("linked rows ({})", parts.join(", "))
        }
    };
    let mut lines = vec![format!(
        "Native frames, left to right, aligned at {place}; gaps between them (nm): {}, stated \
         as {}:",
        tuple(between),
        tuple(stated.iter().map(StatedGap::repr).collect())
    )];
    let mut placed_frames = Vec::new();
    for (((f, native), &dx), held) in frames.iter().zip(&placed).zip(offsets).zip(bridges) {
        lines.push(format!(
            "frame {}, its axis at x = {} um:",
            quoted(&f.name),
            format_g(true_divide(dx, 1000))
        ));
        lines.push(described(
            &native.rows,
            &native.stated,
            &native.stated_words,
            rail_widths,
            "  ",
        ));
        placed_frames.push(PlacedFrame {
            name: f.name.clone(),
            rows: native.rows.iter().map(|r| r.name.clone()).collect(),
            offset: dx,
            envelope: envelope(&native.rows)?,
            // Every shape that it draws, its rows of cells' cells' too.
            extent: devices::bounding(
                (native.shapes.iter())
                    .chain(native.cell_shapes.iter().map(|c| &c.shape))
                    .map(|s| s.rect),
            )?,
            shapes: native.shapes.clone(),
            markers: (native.cell_shapes.iter())
                .filter_map(|c| c.group.map(|g| (c.shape.clone(), g)))
                .collect(),
            bridges: held,
            device_class: native.device_class.clone(),
        });
    }
    let (matched_groups, placed_channels) = sorted_records(matched_groups, placed_channels);
    let mut ring_shapes = Vec::new();
    let mut start = 0;
    for native in &placed {
        ring_shapes.extend(native.ring_shapes.iter().map(|at| start + at));
        start += native.shapes.len();
    }
    Ok(Placement {
        rows: placed.iter().flat_map(|n| n.rows.iter().cloned()).collect(),
        shapes: placed
            .iter()
            .flat_map(|n| n.shapes.iter().cloned())
            .collect(),
        ring_shapes,
        fingers,
        dummies: gathered(&dummies),
        pins,
        objects,
        description: lines.join("\n"),
        object_layers,
        anchors,
        owners,
        reaches: placed
            .iter()
            .flat_map(|n| n.reaches.iter().cloned())
            .collect(),
        stated: placed
            .iter()
            .flat_map(|n| n.stated.iter().copied())
            .collect(),
        stated_words: placed
            .iter()
            .flat_map(|n| n.stated_words.iter().cloned())
            .collect(),
        strips,
        plates,
        diodes,
        object_spaces,
        object_net_spaces,
        object_crosses,
        object_cells,
        no_layers,
        matched_groups,
        placed_channels,
        frames: placed_frames,
        frame_gaps: gaps,
        align: Some(align),
        rings: placed
            .iter()
            .flat_map(|n| n.rings.iter().cloned())
            .collect(),
        least: placed
            .iter()
            .flat_map(|n| n.least.iter().copied())
            .collect(),
        edges,
        stepped: placed
            .iter()
            .flat_map(|n| n.stepped.iter().cloned())
            .collect(),
        beyond: placed
            .iter()
            .flat_map(|n| n.beyond.iter().cloned())
            .collect(),
        marker_bounds: placed
            .iter()
            .flat_map(|n| n.marker_bounds.iter().cloned())
            .collect(),
        device_class: String::new(),
        viewed,
        sized: placed
            .iter()
            .flat_map(|n| n.sized.iter().cloned())
            .collect(),
        units: placed
            .iter()
            .flat_map(|n| n.units.iter().cloned())
            .collect(),
        finger_units: placed
            .iter()
            .flat_map(|n| n.finger_units.iter().cloned())
            .collect(),
        head_cuts: placed
            .iter()
            .flat_map(|n| n.head_cuts.iter().cloned())
            .collect(),
        cell_shapes: placed
            .iter()
            .flat_map(|n| n.cell_shapes.iter().cloned())
            .collect(),
    })
}
