// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A prepared frame finished: its rows of transistors and taps drawn, every
//! row stacked, checked where it stands, and recorded as the frame's
//! placement, with its description.

use std::collections::{BTreeMap, BTreeSet};

use devices::{Rect, Shape, Unit, mos};
use ledare_literals::quoted;
use physical_interface_rust_proto::ledare::Axis;
use placed::{Apart, Edges, Gap};
use python_format::{format_g, true_divide};
use tech::Tech;

use super::fill::{check_fill_exclusion_limit, fill_groups};
use super::images::check_transistor_images;
use super::marker_bands::assemble_marker_bands;
use super::meets::{joined, met_pins, touching};
use super::mixed::{least_measured_mixed, mixed_bands, mixed_wells, plan_mixed};
use super::prepare::PreparedFrame;
use super::reaches::{cells_of, least_limits};
use super::records::{
    Records, instance_nets, instance_row, metal, own_layers, own_nets, passive_row, sorted_records,
    spacing_shapes,
};
use super::tap_rows::{placed_rings, ringed, tap_nets, tap_row};
use super::transistor_rows::{dummies_of, gathered, named_heads, pin_names, untaken_room};
use super::{
    ByName, ByShape, CellShape, Contact, Failure, Given, Native, Placement, Placing, Row,
    TapDistance, cell_name, raised, refused,
};
use crate::declarations::{CellRow, located, unit_count};
use crate::instances as cells;
use crate::planning::{self, MosRow};
use crate::stacking::{self, Second, Setter, Stacked};
use crate::taps as row_taps;
use crate::text::{Value, tuple};
use crate::{Error, Result, building, rings, uncontacted};

/// Build, stack, and finish one prepared frame's rows.
pub(super) fn finish_frame(given: &Given<'_>, prepared: PreparedFrame<'_>) -> Placing<Placement> {
    let PreparedFrame {
        rows,
        cells,
        passive,
        rising,
        words,
        rail_widths,
        actual,
        replay,
        stated_words,
        stated,
        instance_rows,
        pairs,
        drawings,
        spaces,
        mut planned,
        meets,
        images,
        what,
        frame,
        index,
        device_class,
        tech: frame_tech,
        mixed,
    } = prepared;
    let stored_class = stored_device_class(given.tech, device_class.as_deref());
    let frame_given = Given {
        tech: &frame_tech,
        ..*given
    };
    let given = &frame_given;
    let tech = given.tech;
    let frame = frame.as_str();
    // Each row of transistors and taps by its own view, by its index bottom
    // up: a mixed frame's under its markers (proposals/done/mosfet_classes.md,
    // "Step 6 design"), any other frame's its class's.
    let n_cells = cells.len();
    let view_of = |k: usize| -> &Tech {
        match &mixed {
            Some(m) => m.view(n_cells - 1 - k),
            None => tech,
        }
    };
    let views: Vec<&Tech> = (0..n_cells).map(view_of).collect();
    let mut built_cells: Vec<mos::Row> = Vec::new();
    let mut plans: Vec<(String, MosRow)> = Vec::new();
    let columns: Vec<(String, rings::Columns)>;
    if !cells.is_empty() {
        // Each transistor row's regions without a contact, once its groups
        // are planned: by rules 1 to 7, of the block's series nodes that no
        // tap row takes, then kept where a matched group would stand
        // contacted unalike (rule 8).
        let series = uncontacted::untapped(&given.uncontacted.series, tap_nets(rows));
        let mut judged: Vec<&mut MosRow> = Vec::new();
        for (k, plan) in planned.iter_mut().enumerate() {
            if let planning::Row::Mos(plan) = plan {
                plan.uncontacted = uncontacted::joins(views[k], plan, &series)?;
                judged.push(plan);
            }
        }
        uncontacted::alike(&mut judged, &given.uncontacted.matched)?;
        let widths: Vec<building::Widths> = planned
            .iter()
            .filter_map(|r| match r {
                planning::Row::Mos(r) => Some(building::Widths::of(r)),
                planning::Row::Tap(_) => None,
            })
            .collect();
        // Each planned row's untaken nets, by its name, as the plans and the
        // declarations stand in reverse.
        let untaken: Vec<Vec<String>> = cells
            .iter()
            .rev()
            .map(|c| {
                given
                    .untaken
                    .get(&cell_name(c))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
        let mut upright = building::upright_by(
            &views,
            given.least,
            &planned,
            given.single,
            &widths,
            &untaken,
        )?;
        // The heads that the statements of single cuts name by their pins,
        // each row that has one drawn again with them one cut.
        let declared: Vec<&CellRow> = cells.iter().rev().copied().collect();
        let names: Vec<String> = declared.iter().map(|c| cell_name(c)).collect();
        let heads = named_heads(
            &upright,
            &planned,
            &names,
            given.single_at,
            given.single,
            |k, words| {
                let source = match declared[k] {
                    CellRow::Taps(t) => t.source.clone(),
                    CellRow::Transistors(t) => t.source.clone(),
                };
                Failure::Error(Error::Rows(located(
                    &source,
                    &format!("{}: {words}", declared[k].code()),
                )))
            },
        )?;
        let mut transistor_rows = 0;
        for (k, plan) in planned.iter().enumerate() {
            let planning::Row::Mos(plan) = plan else {
                continue;
            };
            let row_widths = &widths[transistor_rows];
            transistor_rows += 1;
            if heads[k].is_empty() {
                continue;
            }
            let nets = untaken.get(k).map_or(&[][..], Vec::as_slice);
            upright[k] = building::build_mos_with(
                views[k],
                given.least,
                plan,
                given.single,
                row_widths,
                nets,
                &heads[k],
            )?;
        }
        for (k, ((built, nets), declaration)) in upright
            .iter()
            .zip(&untaken)
            .zip(cells.iter().rev())
            .enumerate()
        {
            if let Some(words) = untaken_room(
                views[k],
                given.least,
                built,
                nets,
                &cell_name(declaration),
                given.script,
            )? {
                let source = match declaration {
                    CellRow::Taps(t) => t.source.clone(),
                    CellRow::Transistors(t) => t.source.clone(),
                };
                return refused(located(
                    &source,
                    &format!("{}: {words}", declaration.code()),
                ));
            }
        }
        let turning = building::facing(&planned, upright.len())?;
        let mut built: Vec<mos::Row> = Vec::with_capacity(upright.len());
        for (row, turn) in upright.into_iter().zip(turning) {
            built.push(if turn { building::turned(&row)? } else { row });
        }
        for (plan, declaration) in planned.iter().zip(cells.iter().rev()) {
            if let planning::Row::Mos(plan) = plan {
                plans.push((cell_name(declaration), plan.clone()));
            }
        }
        let only: Vec<&mos::Row> = built.iter().filter(|r| r.rail.is_none()).collect();
        // Tap rows span the rows of transistors, or in a frame with none,
        // each tap a substrate tie, the rows of cells, or where there are
        // none, the passive rows, on the frame's axis: as far either side
        // of it as their farther edge, as a passive row stands centred by
        // its own figures, not by its box (an empty place, a capacitor's
        // cuts beside its top plates).
        let (span, centred): (Vec<Rect>, bool) = if !only.is_empty() {
            (Vec::new(), false)
        } else if !instance_rows.is_empty() {
            (
                instance_rows
                    .iter()
                    .map(|r| r.drawn.bbox())
                    .collect::<Result<_>>()?,
                false,
            )
        } else {
            (
                drawings
                    .iter()
                    .map(|(_, d)| d.bbox())
                    .collect::<std::result::Result<_, devices::Error>>()?,
                true,
            )
        };
        let only: Vec<&mos::Row> = if only.is_empty() {
            built.iter().collect()
        } else {
            only
        };
        let (left, right) = if span.is_empty() {
            (
                crate::least(only.iter().map(|r| r.extent().x0))?,
                crate::most(only.iter().map(|r| r.extent().x1))?,
            )
        } else {
            let (left, right) = (
                crate::least(span.iter().map(|r| r.x0))?,
                crate::most(span.iter().map(|r| r.x1))?,
            );
            if centred {
                let half = right.max(-left);
                (-half, half)
            } else {
                (left, right)
            }
        };
        let matched_nets: BTreeSet<String> = built
            .iter()
            .flat_map(|r| {
                r.terminals
                    .iter()
                    .filter(|t| t.matched)
                    .map(|t| t.net.clone())
            })
            .collect();
        let (x0, x1) = (tech.snap_down(left)?, tech.snap_up(right)?);
        let mut tapped = Vec::with_capacity(built.len());
        for (k, (r, declaration)) in built.iter().zip(cells.iter().rev()).enumerate() {
            tapped.push(match declaration {
                CellRow::Taps(t) => tap_row(
                    &Given {
                        tech: views[k],
                        ..*given
                    },
                    r,
                    t,
                    x0,
                    x1,
                    &rail_widths,
                    matched_nets.contains(&r.net),
                )?,
                CellRow::Transistors(_) => r.clone(),
            });
        }
        let found = ringed(
            given,
            &cells,
            tapped,
            &rail_widths,
            &matched_nets,
            mixed.as_ref(),
        )?;
        built_cells = found.0;
        columns = found.1;
        check_transistor_images(given, rows, &images, &cells, &built_cells, &what)?;
    } else {
        columns = Vec::new();
    }
    // Of each row of cells, the pins of it that each meet joins, by the
    // meet's index, whose metal keeps no space from the other row's.
    let met_pins = met_pins(meets, &pairs, &instance_rows);
    let mut stacked_cells: Vec<(String, Stacked)> = Vec::with_capacity(instance_rows.len());
    for (r, pins) in instance_rows.iter().zip(&met_pins) {
        let found = r.drawn.stacked(tech, pins)?;
        stacked_cells.push((r.name.clone(), Stacked::Cells(found)));
    }
    let mut cell_rows = built_cells.into_iter();
    let mut built: Vec<Stacked> = Vec::with_capacity(rows.len());
    for r in rows.iter().rev() {
        if r.passives().is_some() {
            let name = r.name();
            let drawing = drawings
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| d.clone())
                .expect("a passive row's drawing");
            built.push(Stacked::Drawing(drawing));
        } else if let Native::Instances(_) = r {
            let name = r.name();
            let drawn = stacked_cells
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| d.clone())
                .expect("a row of cells as placed");
            built.push(drawn);
        } else {
            built.push(Stacked::Row(cell_rows.next().expect("a row as built")));
        }
    }
    let reversed: Vec<i64> = actual.iter().rev().copied().collect();
    // Two rows of cells abut, edge to edge, only across a gap that a
    // statement pins at 0, which no lowering widens.
    let pinned: Vec<bool> = stated.iter().rev().map(|g| *g == Gap::Pinned(0)).collect();
    // Each passive row's `exclude_fill`, bottom up: two of one, whose fill
    // exclusions the layout merges, keep no space between them.
    let groups = fill_groups(given, rows);
    // A mixed frame's bands and bounds, planned before its rows are stacked
    // with them (proposals/done/mosfet_classes.md, "Step 6 design").
    let plan = match &mixed {
        Some(m) => Some(plan_mixed(given, m, &cells, &built, &reversed, &columns)?),
        None => None,
    };
    let (offsets, abutted) = match &plan {
        Some(p) => (
            stacking::native_offsets_mixed(tech, given.least, &built, &reversed, &p.stacking)?,
            vec![false; built.len().saturating_sub(1)],
        ),
        None => stacking::native_offsets_abutting(
            tech,
            given.least,
            &built,
            &reversed,
            &pinned,
            &groups,
        )?,
    };
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&offsets)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    touching(
        given,
        rows,
        meets,
        &pairs,
        &instance_rows,
        &met_pins,
        &offsets,
    )?;
    joined(given, rows, meets, &pairs, &instance_rows, &offsets)?;
    let (placed_cells, _, _) = cells_of(&placed, &offsets);
    let drawing = match &plan {
        Some(p) => {
            let (wells, _) = mixed_wells(tech, p, &cells, &placed, &columns)?;
            row_taps::drawing_of(&placed, wells.iter().map(|(s, _)| s.rect).collect())?
        }
        None => row_taps::drawing(tech, &placed)?,
    };
    let held = row_taps::check_distances(tech, &planned, &placed_cells, &drawing, &rising)?;
    let cell_names: Vec<String> = cells.iter().rev().map(|c| cell_name(c)).collect();
    let (reaches, stepped) = match &plan {
        Some(p) => least_measured_mixed(
            given,
            p,
            &planned,
            &built,
            &cells,
            &columns,
            &rising,
            &cell_names,
            &offsets,
            &held,
        )?,
        None => least_limits(
            given,
            index,
            &planned,
            &built,
            &groups,
            &rising,
            &cell_names,
            &offsets,
            &held,
        )?,
    };
    let measured: Vec<(String, TapDistance)> = held
        .iter()
        .map(|h| {
            (
                cell_names[h.row].clone(),
                TapDistance {
                    furthest: h.actual,
                    limit: h.limit,
                    taps: h.sides.iter().map(|&j| cell_names[j].clone()).collect(),
                },
            )
        })
        .collect();
    let mut records = Records::default();
    let mut native: Vec<Row> = Vec::with_capacity(rows.len());
    let mut head_cuts: Vec<(String, Shape)> = Vec::new();
    let mut cell_shapes: Vec<CellShape> = Vec::new();
    for ((declaration, drawn), &offset) in rows
        .iter()
        .zip(placed.iter().rev())
        .zip(offsets.iter().rev())
    {
        let name = declaration.name();
        if let Native::Instances(declared) = declaration {
            let drawn = instance_rows
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.drawn.moved(0, offset))
                .expect("a row of cells as placed");
            let groups = cells::fill_tags(tech, &cells::refs(&drawn.cells));
            cell_shapes.extend(
                drawn
                    .shapes()
                    .into_iter()
                    .zip(groups)
                    .map(|(shape, group)| CellShape {
                        shape,
                        row: name.clone(),
                        group,
                    }),
            );
            native.push(instance_row(
                tech,
                declaration,
                &drawn,
                offset,
                &mut records,
                frame,
                instance_nets(given, declared),
            )?);
            continue;
        }
        let drawn = match drawn {
            Stacked::Cells(_) => unreachable!("a row of cells, placed above"),
            Stacked::Drawing(d) => {
                native.push(passive_row(
                    tech,
                    declaration,
                    d,
                    offset,
                    &mut records,
                    frame,
                )?);
                continue;
            }
            Stacked::Row(r) => r,
        };
        let Native::Cell(cell) = declaration else {
            return Err(Failure::Error(Error::Assertion(String::new())));
        };
        for s in &drawn.shapes {
            records.owners.insert(s, name.clone());
        }
        let mut contacts = Vec::with_capacity(drawn.terminals.len());
        let shapes = spacing_shapes(&drawn.shapes);
        for (key, terminal) in pin_names(&name, &drawn.terminals) {
            // The cuts of a head that a statement names by this pin, which
            // the row drew with one cut, under the pin's name.
            if terminal.side == "gate" {
                head_cuts.extend(
                    (drawn.heads.iter())
                        .filter(|h| {
                            h.cut.net == terminal.net
                                && (h.strap.x0, h.strap.x1)
                                    == (terminal.strap.x0, terminal.strap.x1)
                        })
                        .map(|h| (key.clone(), h.cut.clone())),
                );
            }
            let strap = spacing::Shape {
                layer: "m1",
                rect: terminal.strap,
                net: &terminal.net,
            };
            let (window, support) = placed::window::vertical_window(tech, &key, &strap, &shapes)
                .map_err(|e| match e {
                    placed::window::Error::Tech(e) => Failure::from(e),
                    placed::window::Error::Uncovered(words) => Failure::Error(Error::Rows(words)),
                    placed::window::Error::Empty(e) => Failure::from(e),
                })?;
            if terminal.side != "gate" && terminal.side != "sd" {
                return Err(Failure::Error(Error::Assertion(String::new())));
            }
            let contact = Contact {
                name: key.clone(),
                shape: Shape::new("m1", window, &terminal.net),
                region: support,
                kind: terminal.side,
                up: Some(terminal.strap.cy() > drawn.active.cy()),
                matched: terminal.matched,
                upright: false,
                no_cuts: Vec::new(),
                scope: String::new(),
                device: String::new(),
                terminal: String::new(),
                site_key: String::new(),
                optional_site: false,
                site_region: None,
                site_orientation: Axis::AXIS_UNSPECIFIED,
                site_designated_rect: None,
                site_designated_orientation: Axis::AXIS_UNSPECIFIED,
                site_mating_ends: Vec::new(),
                site_origins: Vec::new(),
                checked_site: false,
            };
            records.pins.insert(&key, contact.shape.clone());
            records.objects.insert(&contact.obstacle(), support);
            records.anchors.insert(&key, name.clone());
            records.anchors.insert(&contact.obstacle(), name.clone());
            contacts.push(contact);
        }
        let mut rail = None;
        if let Some(r) = drawn.rail {
            let key = format!("{name}.rail");
            let contact = Contact {
                name: key.clone(),
                shape: Shape::new("m1", r, &drawn.net),
                region: r,
                kind: "rail",
                up: None,
                matched: false,
                upright: false,
                no_cuts: Vec::new(),
                scope: String::new(),
                device: String::new(),
                terminal: String::new(),
                site_key: String::new(),
                optional_site: false,
                site_region: None,
                site_orientation: Axis::AXIS_UNSPECIFIED,
                site_designated_rect: None,
                site_designated_orientation: Axis::AXIS_UNSPECIFIED,
                site_mating_ends: Vec::new(),
                site_origins: Vec::new(),
                checked_site: false,
            };
            records.pins.insert(&key, contact.shape.clone());
            records.objects.insert(&contact.obstacle(), r);
            records.anchors.insert(&key, name.clone());
            records.anchors.insert(&contact.obstacle(), name.clone());
            rail = Some(contact);
        }
        let bound = format!("row.{name}");
        records.objects.insert(&bound, drawn.active);
        records.anchors.insert(&bound, name.clone());
        records
            .object_layers
            .insert(&bound, own_layers(tech, &drawn.shapes));
        let metal = metal(
            &name,
            &drawn.shapes,
            &mut records.objects,
            &mut records.anchors,
        )?;
        let extent = devices::bounding(drawn.shapes.iter().map(|s| s.rect))?;
        contacts.sort_by(|a, b| (a.shape.rect.cx(), &a.name).cmp(&(b.shape.rect.cx(), &b.name)));
        native.push(Row {
            declaration: declaration.clone(),
            name: name.clone(),
            active: drawn.active,
            envelope: Rect::checked(extent.x0, drawn.bottom, extent.x1, drawn.top)?,
            contacts,
            rail,
            nets: own_nets(&[cell], given.devices),
            offset,
            frame: frame.to_string(),
            clearance: 0,
            tap_distance: measured
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, t)| t.clone()),
            metal,
            plan: plans
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, p)| p.clone()),
            placements: Vec::new(),
            markers: match &mixed {
                Some(m) => cells
                    .iter()
                    .position(|c| cell_name(c) == name)
                    .map(|k| m.markers[k].clone())
                    .unwrap_or_default(),
                None => Vec::new(),
            },
            placed_instances: Vec::new(),
            subcell_twice_axis_y: None,
        });
    }
    let mut ring_tops = Vec::new();
    let rings = placed_rings(
        given,
        &cells,
        &placed_cells,
        &columns,
        &mut records.owners,
        &mut ring_tops,
        mixed.as_ref(),
    )?;
    // Each placed row's index in `placed` by its name, and its offset.
    let index_of = |name: &str| -> usize {
        let k = rows.iter().position(|r| r.name() == name).expect("a row");
        rows.len() - 1 - k
    };
    let mut ring_columns = Vec::new();
    let mut column_rows = Vec::new();
    for ring in &rings {
        let (low, high) = (index_of(&ring.taps.1), index_of(&ring.taps.0));
        let row = |i: usize| match &placed[i] {
            Stacked::Row(r) => r.clone(),
            Stacked::Drawing(_) | Stacked::Cells(_) => unreachable!("a ring's tap row"),
        };
        let found = &columns
            .iter()
            .find(|(n, _)| *n == ring.name)
            .expect("a ring's columns")
            .1;
        ring_columns.push(stacking::RingColumns {
            taps: ring.columns,
            layer: stacking::implant_of(&ring.kind).to_string(),
            meeting: rings::meeting(found, tech)?,
            rows: (row(low), row(high)),
        });
        column_rows.push((low, high));
    }
    let mut seconds = Vec::new();
    let mut second_rows = Vec::new();
    for ring in rings.iter().filter(|r| !r.around.is_empty()) {
        let inner = rings
            .iter()
            .find(|r| r.name == ring.around)
            .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
        let (low, high) = (index_of(&ring.taps.1), index_of(&ring.taps.0));
        let row = |i: usize| match &placed[i] {
            Stacked::Row(r) => r.clone(),
            Stacked::Drawing(_) | Stacked::Cells(_) => unreachable!("a ring's tap row"),
        };
        let mut around = vec![inner.columns.0, inner.columns.1];
        for name in [&inner.taps.0, &inner.taps.1] {
            if let Stacked::Row(r) = &placed[index_of(name)] {
                around.push(r.active);
            }
        }
        seconds.push(Second {
            kind: ring.kind.clone(),
            columns: ring.columns,
            taps: (row(low), row(high)),
            inner: devices::bounding(around)?,
        });
        second_rows.push((low, high));
    }
    let implants = match &plan {
        Some(p) => stacking::edged_by(
            tech,
            &placed,
            &ring_columns,
            &seconds,
            &|i, r| p.stacking.reach(i, r),
            &|k| p.annulus(tech, second_rows[k]),
        )?,
        None => stacking::edged(tech, &placed, &ring_columns, &seconds)?,
    };
    // The rows' shapes, bottom up: a row of cells' none, its cells' shapes
    // being the instances' that the drawing step places.
    let mut shapes: Vec<Shape> = Vec::new();
    let mut sized: Vec<devices::Sized> = Vec::new();
    let mut units: Vec<Unit> = Vec::new();
    let mut finger_units: Vec<Unit> = Vec::new();
    for r in &placed {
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
    let mut ring_shapes = Vec::with_capacity(rings.len());
    for ring in &rings {
        ring_shapes.push(shapes.len());
        shapes.extend(ring.shapes.iter().cloned());
    }
    shapes.extend(implants.iter().map(|(s, _)| s.clone()));
    let mut fingers: ByName<i64> = ByName::default();
    let mut dummies = Vec::new();
    for (r, plan) in placed_cells.iter().zip(planned.iter()) {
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
    for r in &passive {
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
    let description = format!(
        "Native rows (top to bottom):\n{}",
        described(&native, &stated, &stated_words, &words, "")
    );
    // Each edge by the row that sets it, by name, and how far above its
    // offset it stands.
    let at = |setter: Setter, y: i64| -> (String, i64) {
        let i = match setter {
            Setter::Placed(i) => i,
            Setter::Column(k, end) => {
                if end == 0 {
                    column_rows[k].0
                } else {
                    column_rows[k].1
                }
            }
            Setter::Second(k, end) => {
                if end == 0 {
                    second_rows[k].0
                } else {
                    second_rows[k].1
                }
            }
        };
        (rows[rows.len() - 1 - i].name(), y - offsets[i])
    };
    let mut edges: ByShape<Edges> = ByShape::default();
    for (s, (low, high)) in &implants {
        edges.insert(s, (at(low.row, low.y), at(high.row, high.y)));
    }
    for (k, ring) in rings.iter().enumerate() {
        let (low, high) = column_rows[k];
        for s in ring.shapes.iter().filter(|s| s.layer == "tap") {
            edges.insert(
                s,
                (
                    at(Setter::Placed(low), s.rect.y0),
                    at(Setter::Placed(high), s.rect.y1),
                ),
            );
        }
    }
    // A ring's conductor piece: its bottom by the row that owns it, its top
    // by the row above, at whose bottom it stands. No reader of the edges
    // but the lowering's moving shapes takes them of a shape that a row
    // owns, so the seams and the stacking read the piece as before.
    for (piece, above) in &ring_tops {
        let own = records.owners.get(piece).expect("a ring's piece's owner");
        edges.insert(
            piece,
            (
                at(Setter::Placed(index_of(own)), piece.rect.y0),
                at(Setter::Placed(index_of(above)), piece.rect.y1),
            ),
        );
    }
    // Of a mixed frame, the rows whose views each well and each ring's
    // column tap are read by (`Rows.viewed`), top down.
    let mut viewed: ByShape<Vec<String>> = ByShape::default();
    if let Some(m) = &mixed {
        for (s, (low, _)) in implants.iter().filter(|(s, _)| s.layer == "nwell") {
            let at = match low.row {
                Setter::Placed(i) => i,
                Setter::Second(k, _) => second_rows[k].0,
                Setter::Column(k, _) => column_rows[k].0,
            };
            if let Some(well) = m.wells[n_cells - 1 - at] {
                let names: Vec<String> = (0..n_cells)
                    .filter(|&k| m.wells[k] == Some(well))
                    .map(|k| cell_name(cells[k]))
                    .collect();
                viewed.insert(s, names);
            }
        }
        for (k, ring) in rings.iter().enumerate() {
            let (low, high) = column_rows[k];
            let names: Vec<String> = (n_cells - 1 - high..=n_cells - 1 - low)
                .map(|j| cell_name(cells[j]))
                .collect();
            for s in ring.shapes.iter().filter(|s| s.layer == "tap") {
                viewed.insert(s, names.clone());
            }
        }
    }
    let marker_bounds = match &plan {
        Some(p) => mixed_bands(given, p, &mut shapes, &records.owners, &mut edges, &offsets)?,
        None => assemble_marker_bands(
            tech,
            given.least,
            rows,
            &built,
            &groups,
            &offsets,
            &mut shapes,
            &records.owners,
            &mut edges,
        )?,
    };
    // A mixed frame's leasts and its bounds beyond a neighbour, which hold
    // whatever the gaps stated; any other frame's as `least_apart` gives them.
    let (least, bounds, mixed_beyond) = match &plan {
        Some(p) => {
            let (leasts, given_bounds) =
                stacking::least_mixed(tech, given.least, &built, &p.stacking)?;
            let beyond: Vec<Apart> = given_bounds
                .into_iter()
                .map(|k| {
                    let (b, reason) = &p.stacking.beyond[k];
                    Apart {
                        lower: p.names[b.lower].clone(),
                        upper: p.names[b.upper].clone(),
                        least: b.least,
                        reason: reason.clone(),
                    }
                })
                .collect();
            (leasts, Vec::new(), beyond)
        }
        None => {
            let (least, bounds) = stacking::least_apart(
                tech,
                given.least,
                &built,
                &offsets,
                &abutted,
                &groups,
                &stated.iter().rev().cloned().collect::<Vec<Gap>>(),
            )?;
            (least, bounds, Vec::new())
        }
    };
    // Each bound by its rows' names; `built` is bottom up, `rows` top down.
    let mut beyond: Vec<Apart> = bounds
        .into_iter()
        .map(|b| {
            let (lower, upper) = (
                rows[rows.len() - 1 - b.lower].name(),
                rows[rows.len() - 1 - b.upper].name(),
            );
            let reason = format!(
                "row {upper} at least {} um above row {lower}: the rules that a passive row \
                 keeps beyond its neighbour",
                format_g(true_divide(b.least, 1000))
            );
            Apart {
                lower,
                upper,
                least: b.least,
                reason,
            }
        })
        .collect();
    beyond.extend(mixed_beyond);
    if !replay {
        check_fill_exclusion_limit(
            given,
            rows,
            &stated,
            &beyond,
            &placed,
            &offsets,
            &instance_rows,
        )?;
    }
    let mut object_spaces: ByName<Vec<(String, i64)>> = ByName::default();
    for (n, by) in spaces {
        object_spaces.insert(&format!("row.{n}"), by);
    }
    object_spaces.update(&records.object_spaces);
    let (matched_groups, placed_channels) =
        sorted_records(records.matched_groups, records.placed_channels);
    Ok(Placement {
        rows: native,
        shapes,
        ring_shapes,
        fingers,
        dummies: gathered(&dummies),
        pins: records.pins,
        objects: records.objects,
        description,
        object_layers: records.object_layers,
        anchors: records.anchors,
        owners: records.owners,
        reaches,
        stated,
        stated_words,
        strips,
        plates,
        diodes,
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
        rings,
        least: least.into_iter().rev().collect(),
        edges,
        stepped,
        beyond,
        marker_bounds,
        device_class: stored_class,
        viewed,
        sized,
        units,
        finger_units,
        head_cuts,
        cell_shapes,
    })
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
