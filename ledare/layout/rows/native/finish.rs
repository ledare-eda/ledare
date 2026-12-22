// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A prepared frame finished: its rows of transistors and taps drawn, every
//! row stacked, checked where it stands, and recorded as the frame's
//! placement, with its description.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::Mosfet;
use devices::{Shape, Unit, mos};
use ledare_literals::quoted;
use placed::Gap;
use python_format::{format_g, true_divide};
use tech::Tech;

use super::drawn_rows::{drawn_rows, leave_uncontacted};
use super::fill::check_fill_exclusion_limit;
use super::implants::PlacedRings;
use super::marker_bands::assemble_marker_bands;
use super::mixed::mixed_bands;
use super::prepare::PreparedFrame;
use super::reaches::measured_rows;
use super::records::{recorded_rows, sorted_records};
use super::stacked::{StackedRows, stack};
use super::transistor_rows::{dummies_of, gathered};
use super::{ByName, Given, Native, Placement, Placing, Row};
use crate::declarations::{CellRow, unit_count};
use crate::planning;
use crate::stacking::Stacked;
use crate::text::{Value, tuple};

/// Build, stack, and finish one prepared frame's rows.
pub(super) fn finish_frame(
    given: &Given<'_>,
    mut prepared: PreparedFrame<'_>,
) -> Placing<Placement> {
    let device_class = stored_device_class(given.tech, prepared.device_class.as_deref());
    leave_uncontacted(given.uncontacted, &mut prepared)?;
    let prepared = &prepared;
    let given = &Given {
        tech: &prepared.tech,
        ..*given
    };
    let stacked = stack(given, prepared, drawn_rows(given, prepared)?)?;
    let measured = measured_rows(given, prepared, &stacked)?;
    let (rows, mut records) = recorded_rows(given, prepared, &stacked, &measured.distances)?;
    let rings = PlacedRings::of(given, prepared, &stacked, &mut records.owners)?;
    let mut drawn = drawn_shapes(&stacked, &rings);
    let counts = counted(given, prepared, &stacked.cells);
    let description = format!(
        "Native rows (top to bottom):\n{}",
        described(
            &rows,
            &prepared.stated,
            &prepared.stated_words,
            &prepared.words,
            ""
        )
    );
    let mut edges = rings.edges(prepared, &stacked, &records.owners);
    let viewed = (prepared.mixed.as_ref())
        .map(|mixed| rings.viewed(mixed, &prepared.cells))
        .unwrap_or_default();
    let shapes = &mut drawn.shapes;
    let marker_bounds = match &stacked.plan {
        Some(p) => mixed_bands(
            given,
            p,
            shapes,
            &records.owners,
            &mut edges,
            &stacked.offsets,
        )?,
        None => assemble_marker_bands(
            given,
            prepared,
            &stacked,
            shapes,
            &records.owners,
            &mut edges,
        )?,
    };
    let (least, beyond) = stacked.leasts(given, prepared)?;
    if !prepared.replay {
        check_fill_exclusion_limit(given, prepared, &stacked, &beyond)?;
    }
    let mut object_spaces: ByName<Vec<(String, i64)>> = ByName::default();
    for (n, by) in &prepared.spaces {
        object_spaces.insert(&format!("row.{n}"), by.clone());
    }
    object_spaces.update(&records.object_spaces);
    let (matched_groups, placed_channels) =
        sorted_records(records.matched_groups, records.placed_channels);
    Ok(Placement {
        rows,
        shapes: drawn.shapes,
        ring_shapes: drawn.ring_shapes,
        fingers: counts.fingers,
        dummies: gathered(&counts.dummies),
        pins: records.pins,
        objects: records.objects,
        description,
        object_layers: records.object_layers,
        anchors: records.anchors,
        owners: records.owners,
        reaches: measured.reaches,
        stated: prepared.stated.clone(),
        stated_words: prepared.stated_words.clone(),
        strips: counts.strips,
        plates: counts.plates,
        diodes: counts.diodes,
        object_spaces,
        object_net_spaces: records.object_net_spaces,
        object_crosses: records.object_crosses,
        object_cells: records.object_cells,
        no_layers: records.no_layers,
        matched_groups,
        placed_channels,
        frames: Vec::new(),
        frame_gaps: Vec::new(),
        align: None,
        rings: rings.rings,
        least: least.into_iter().rev().collect(),
        edges,
        stepped: measured.stepped,
        beyond,
        marker_bounds,
        device_class,
        viewed,
        sized: drawn.sized,
        units: drawn.units,
        finger_units: drawn.finger_units,
        head_cuts: records.head_cuts,
        cell_shapes: records.cell_shapes,
    })
}

/// The shapes that a frame draws, with its records of what they draw.
struct DrawnShapes {
    shapes: Vec<Shape>,
    /// Where each ring's shapes start among `shapes`.
    ring_shapes: Vec<usize>,
    sized: Vec<devices::Sized>,
    units: Vec<Unit>,
    finger_units: Vec<Unit>,
}

/// The frame's shapes in the order that they are drawn: its rows', its
/// rings' and its implants' and wells'.
fn drawn_shapes(stacked: &StackedRows<'_>, rings: &PlacedRings) -> DrawnShapes {
    // The rows' shapes, bottom up: a row of cells' none, its cells' shapes
    // being the instances' that the drawing step places.
    let mut shapes: Vec<Shape> = Vec::new();
    let mut sized: Vec<devices::Sized> = Vec::new();
    let mut units: Vec<Unit> = Vec::new();
    let mut finger_units: Vec<Unit> = Vec::new();
    for r in &stacked.placed {
        match r {
            Stacked::Row(r) => {
                shapes.extend(r.shapes.iter().cloned());
                sized.extend(r.sized.iter().cloned());
                finger_units.extend(r.channels.iter().cloned());
            }
            Stacked::Cells(_) => {}
            Stacked::Drawing(d) => {
                shapes.extend(d.shapes.iter().cloned());
                sized.extend(d.sized.iter().cloned());
                units.extend(d.units.iter().cloned());
            }
        }
    }
    let mut ring_shapes = Vec::with_capacity(rings.rings.len());
    for ring in &rings.rings {
        ring_shapes.push(shapes.len());
        shapes.extend(ring.shapes.iter().cloned());
    }
    shapes.extend(rings.implants.iter().map(|(s, _)| s.clone()));
    DrawnShapes {
        shapes,
        ring_shapes,
        sized,
        units,
        finger_units,
    }
}

/// What a frame draws of each of the schematic's devices, by its name: the
/// fingers of its transistors, the strips of its resistors, the plates of
/// its capacitors and its diodes, each once; and its dummies' MOSFETs.
struct Counts {
    fingers: ByName<i64>,
    dummies: Vec<Mosfet>,
    strips: ByName<i64>,
    plates: ByName<i64>,
    diodes: ByName<i64>,
}

/// What the frame draws of its devices, `cells` its rows of transistors and
/// taps as drawn, bottom up.
fn counted(given: &Given<'_>, prepared: &PreparedFrame<'_>, cells: &[mos::Row]) -> Counts {
    let mut fingers: ByName<i64> = ByName::default();
    let mut dummies = Vec::new();
    for (r, plan) in cells.iter().zip(prepared.planned.iter()) {
        for (device, count) in &r.fingers {
            let had = fingers.get(device).copied().unwrap_or(0);
            fingers.insert(device, had + count);
        }
        let plan = match plan {
            planning::Row::Mos(p) => Some(p),
            planning::Row::Tap(_) => None,
        };
        dummies.extend(dummies_of(given, r, plan));
    }
    let mut strips: ByName<i64> = ByName::default();
    let mut plates: ByName<i64> = ByName::default();
    let mut diodes: ByName<i64> = ByName::default();
    for r in &prepared.passive {
        match r {
            Native::Resistors(d) => {
                for n in d.names() {
                    strips.insert(&n, given.resistors[&n].multiplier);
                }
            }
            Native::Capacitors(d) => {
                for n in &d.names {
                    plates.insert(n, given.capacitors[n].multiplier);
                }
            }
            Native::CapacitorUnits(d) => {
                for n in d.names() {
                    let had = plates.get(&n).copied().unwrap_or(0);
                    let drawn = i64::try_from(unit_count(d, &n)).expect("units within 64 bits");
                    plates.insert(&n, had + drawn);
                }
            }
            Native::Diodes(d) => {
                for n in &d.names {
                    diodes.insert(n, 1);
                }
            }
            _ => {}
        }
    }
    Counts {
        fingers,
        dummies,
        strips,
        plates,
        diodes,
    }
}

/// One frame's rows, top to bottom, where they are, and their gaps, as
/// placed and as stated (native.py's `_described`).
pub(super) fn described(
    rows: &[Row],
    stated: &[Gap],
    words: &[String],
    rail_widths: &[(String, String)],
    indent: &str,
) -> String {
    let framed = rows.iter().any(|r| !r.frame.is_empty());
    let mut lines: Vec<String> = rows
        .iter()
        .map(|r| {
            let g = |v: i64| format_g(true_divide(v, 1000));
            let across = if framed {
                format!("x = {} to {} um, ", g(r.active.x0), g(r.active.x1))
            } else {
                String::new()
            };
            let distance = r
                .tap_distance
                .as_ref()
                .map(|t| format!("; {}", t.describe()))
                .unwrap_or_default();
            format!(
                "{}: active {across}y = {} to {} um{distance}",
                r.declaration.code(),
                g(r.active.y0),
                g(r.active.y1)
            )
        })
        .collect();
    let mut tail = Vec::new();
    if stated.iter().any(|g| matches!(g, Gap::AtLeast(_))) {
        let placed: Vec<String> = rows
            .windows(2)
            .map(|w| (w[0].envelope.y0 - w[1].envelope.y1).to_string())
            .collect();
        tail.push(format!(
            "gaps (nm): {}, stated as ({})",
            tuple(placed),
            words.join(", ")
        ));
    } else {
        tail.push(format!("minimum gaps (nm): {}", tuple(words.to_vec())));
    }
    let mut widths: BTreeMap<String, String> = BTreeMap::new();
    for (n, w) in rail_widths {
        if rows.iter().any(|r| r.name == *n) {
            widths.insert(n.clone(), w.clone());
        }
    }
    for r in rows {
        if let Native::Cell(CellRow::Taps(t)) = &r.declaration
            && t.rail_width != Value::None
        {
            widths.insert(r.name.clone(), t.rail_width.repr());
        }
    }
    if !widths.is_empty() {
        let items: Vec<String> = widths
            .iter()
            .map(|(n, w)| format!("{}: {w}", quoted(n)))
            .collect();
        tail.push(format!("rail widths (nm): {{{}}}", items.join(", ")));
    }
    lines.extend(tail);
    lines
        .iter()
        .map(|line| format!("{indent}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Stored device class name for a frame: omitted ("") when the frame has no
/// MOSFET class or its class is the descriptor's one marker-free class, so
/// existing stored records stay byte-identical.
fn stored_device_class(tech: &Tech, frame_class: Option<&str>) -> String {
    match frame_class {
        Some(cls) if tech.base_mos_class() != Some(cls) => cls.to_string(),
        _ => String::new(),
    }
}
