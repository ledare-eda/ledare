// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' placement on messages, `place(PlaceRequest) -> PlaceResult`
//! (rows/placement.proto), which ledare.layout.rows._placement's
//! `place` calls and the Stick front end may call as it is: the request
//! read into the placement's own values ([`native::place`],
//! [`native::place_frames`]), and the placement written into the result,
//! the lowering's rows (rows/placed.proto) and what only the caller reads;
//! and the declarations written into their message, as Python's API makes
//! them.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    DeviceRect, Library, NamedCut, Placement as PlacementMessage, Rect as RectMessage,
    Shape as ShapeMessage, SizedCut,
};
use circuit_rust_proto::ledare::{Instance, Module, device, module, port};
use devices::passives::{Capacitor, Diode, Resistor};
use devices::{Rect, Shape};
use ledare_literals::quoted;
use physical_interface_rust_proto::ledare::{Axis, PhysicalInterface};
use placed::{Align, Gap};
use placed_rust_proto::ledare::rows as view;
use placement_rust_proto::ledare::rows as message;
use tech::{LeastRows, Tech};

use crate::declarations::{
    self, CapacitorUnits, Capacitors, CellRow, Diodes, Half, Instances, LineUp, Meet, PinFilter,
    PinRef, Pins, Resistors, RowImage, Taps, Transistors,
};
use crate::instances::{Children, Subcell};
use crate::native::{self, Failure, Frame, Given, Native, Placement, StatedGap};
use crate::text::Value;
use crate::{
    Error,
    checking::{Devices, Grounds},
};

/// The rows placed as `request` asks, or why they can't be.
pub fn place(request: &message::PlaceRequest) -> message::PlaceResult {
    let found = placed(request);
    message::PlaceResult {
        result: Some(match found {
            Ok(placement) => {
                message::place_result::Result::Placed(Box::new(placed_message(&placement)))
            }
            Err(failure) => {
                message::place_result::Result::Problems(Box::new(problems(request, failure)))
            }
        }),
        ..Default::default()
    }
}

fn placed(request: &message::PlaceRequest) -> Result<Placement, Failure> {
    let tech = Tech::new(request.rules.as_option().cloned().unwrap_or_default())
        .map_err(|e| Failure::Error(e.into()))?;
    let least = LeastRows::of(request.least_rows.iter().map(String::as_str));
    let circuit = request.circuit.as_option().cloned().unwrap_or_default();
    let (devices, resistors, capacitors, diodes) = circuit_of(&circuit);
    let mut instances: BTreeMap<String, Instance> = match &circuit.body {
        Some(module::Body::Netlist(netlist)) => netlist
            .instances
            .iter()
            .map(|i| (i.name.clone(), i.clone()))
            .collect(),
        _ => BTreeMap::new(),
    };
    let (mut cells, differing) = cells_of(&request.cells);
    let mut modules: BTreeMap<String, Module> = request
        .modules
        .iter()
        .map(|m| (m.name.clone(), m.clone()))
        .collect();
    let subcells = subcells_of(
        &request.subcells,
        &circuit,
        &mut instances,
        &mut cells,
        &mut modules,
    )
    .map_err(|words| Failure::Error(Error::Rows(words)))?;
    let grounds: Grounds = circuit
        .ports
        .iter()
        .filter(|p| p.role == port::Role::GROUND)
        .map(|p| p.name.clone())
        .collect();
    let matched: BTreeSet<String> = request.matched.iter().cloned().collect();
    let current: Vec<Vec<String>> = request.current.iter().map(|m| m.members.clone()).collect();
    let rows = rows_digest(request);
    let fill_groups: Vec<native::FillGroup> = request
        .declarations
        .as_option()
        .map(|d| {
            d.fill_groups
                .iter()
                .map(|g| native::FillGroup {
                    instances: g.instances.clone(),
                    rows: g.rows.clone(),
                    source: g.source.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let units: BTreeMap<String, i64> = (request.units.iter())
        .map(|u| (u.device.clone(), u.count))
        .collect();
    let untaken: BTreeMap<String, Vec<String>> = (request.untaken.iter())
        .map(|u| (u.row.clone(), u.nets.clone()))
        .collect();
    let child_interfaces: BTreeMap<String, PhysicalInterface> = request
        .child_interfaces
        .iter()
        .filter_map(|ci| {
            ci.interface
                .as_option()
                .map(|iface| (ci.instance.clone(), iface.clone()))
        })
        .collect();
    let uncontacted = crate::uncontacted::Circuit::of(&circuit);
    let given = Given {
        tech: &tech,
        least,
        devices: &devices,
        grounds: &grounds,
        resistors: &resistors,
        capacitors: &capacitors,
        diodes: &diodes,
        children: Children {
            instances: &instances,
            cells: &cells,
            differing: &differing,
            modules: &modules,
            subcells: &subcells,
            child_interfaces: Some(&child_interfaces),
        },
        matched: &matched,
        current: &current,
        single: &request.single,
        single_at: &request.single_at,
        untaken: &untaken,
        uncontacted: &uncontacted,
        script: request.script,
        rows,
        fill_groups: &fill_groups,
        units: &units,
    };
    let rail_widths: Vec<(String, Value)> = request
        .rail_widths
        .iter()
        .map(|w| (w.row.clone(), value_of(w.nm.as_option())))
        .collect();
    let declarations = request
        .declarations
        .as_option()
        .cloned()
        .unwrap_or_default();
    declared(&declarations)?;
    nets_known(&declarations, &circuit)?;
    let again = request.again.as_option();
    let at: Option<Vec<Vec<i64>>> = again
        .and_then(|a| a.at.as_option())
        .map(|at| at.frames.iter().map(|g| g.nm.clone()).collect());
    let apart: Option<Vec<i64>> = again
        .and_then(|a| a.apart.as_option())
        .map(|apart| apart.nm.clone());
    let meets: Vec<Meet> = declarations.meets.iter().map(meet_of).collect();
    let line_ups: Vec<LineUp> = declarations.line_ups.iter().map(line_up_of).collect();
    if let Some(frame) = rows_of(&declarations) {
        let rows: Vec<Native> = frame.rows.iter().map(native_of).collect();
        let declared: Vec<StatedGap> = frame.gaps.iter().map(gap_of).collect();
        let images = images_of(frame);
        return match at.as_ref().and_then(|at| at.first()) {
            Some(gaps) => {
                let gaps: Vec<StatedGap> = gaps.iter().map(|&nm| StatedGap::Nm(nm)).collect();
                let stated = if declared.is_empty() {
                    vec![StatedGap::AtLeast(0); rows.len().saturating_sub(1)]
                } else {
                    declared
                };
                native::place(
                    &given,
                    &rows,
                    &gaps,
                    Some(&stated),
                    &rail_widths,
                    &meets,
                    &line_ups,
                    &images,
                )
            }
            None => native::place(
                &given,
                &rows,
                &declared,
                None,
                &rail_widths,
                &meets,
                &line_ups,
                &images,
            ),
        };
    }
    let frames: Vec<Option<Frame>> = declarations
        .frames
        .iter()
        .map(|f| {
            (!f.other).then(|| Frame {
                name: f.name.clone(),
                rows: f.rows.iter().map(native_of).collect(),
                gaps: f.gaps.iter().map(gap_of).collect(),
                images: images_of(f),
            })
        })
        .collect();
    let gaps: Vec<StatedGap> = declarations.gaps.iter().map(gap_of).collect();
    let align_links = align_links_of(&declarations.align_links)?;
    native::place_frames_linked(
        &given,
        &frames,
        &gaps,
        &value_of(declarations.align.as_option()),
        &align_links,
        &rail_widths,
        at.as_deref(),
        apart.as_deref(),
        &meets,
        &line_ups,
    )
}

/// Convert one `AlignAnchor` message recursively into [`native::DeclaredAlignAnchor`].
fn align_anchor_of(
    anchor: Option<&message::AlignAnchor>,
) -> Result<native::DeclaredAlignAnchor, Failure> {
    let Some(anchor) = anchor else {
        return Err(Failure::Error(Error::Rows(
            "place_frames align_links: an alignment link's anchor is unset".to_string(),
        )));
    };
    match anchor.kind.as_known() {
        Some(message::align_anchor::Kind::TOP) => Ok(native::DeclaredAlignAnchor::Top),
        Some(message::align_anchor::Kind::BOTTOM) => Ok(native::DeclaredAlignAnchor::Bottom),
        Some(message::align_anchor::Kind::ROW) => {
            Ok(native::DeclaredAlignAnchor::Row(anchor.row.clone()))
        }
        Some(message::align_anchor::Kind::LANDMARK) => Ok(native::DeclaredAlignAnchor::Landmark {
            instance: anchor.instance.clone(),
            landmark: anchor.landmark.clone(),
        }),
        Some(message::align_anchor::Kind::SITE) => Ok(native::DeclaredAlignAnchor::Site {
            instance: anchor.instance.clone(),
            port: anchor.port.clone(),
            site: anchor.site.clone(),
        }),
        Some(message::align_anchor::Kind::MIDLINE_PAIR) => {
            let first = align_anchor_of(anchor.first.as_option())?;
            let second = align_anchor_of(anchor.second.as_option())?;
            Ok(native::DeclaredAlignAnchor::MidlinePair(
                Box::new(first),
                Box::new(second),
            ))
        }
        Some(message::align_anchor::Kind::CONTACT_SET) => {
            let Some(pin_set) = anchor.contact_set.as_option() else {
                return Err(Failure::Error(Error::Rows(
                    "place_frames align_links: CONTACT_SET anchor is missing `contact_set`"
                        .to_string(),
                )));
            };
            let mut parts = Vec::with_capacity(anchor.contact_parts.len());
            for part in &anchor.contact_parts {
                let end = match part.end.as_known() {
                    Some(message::contact_part::End::INNER) => native::PinPartEnd::Inner,
                    Some(message::contact_part::End::OUTER) => native::PinPartEnd::Outer,
                    None => {
                        return Err(Failure::Error(Error::Rows(format!(
                            "place_frames align_links: unknown ContactPart end {}",
                            part.end.to_i32()
                        ))));
                    }
                };
                parts.push(native::PinPart {
                    end,
                    count: part.count,
                });
            }
            Ok(native::DeclaredAlignAnchor::ContactSet {
                pins: pins_of(Some(pin_set)),
                parts,
            })
        }
        _ => Err(Failure::Error(Error::Rows(
            "place_frames align_links: an alignment link's anchor kind is unset".to_string(),
        ))),
    }
}

/// Convert `Declarations.align_links` into [`native::DeclaredAlignLink`]s,
/// refusing negative frame indices or unset/unknown anchor kinds.
fn align_links_of(links: &[message::AlignLink]) -> Result<Vec<native::DeclaredAlignLink>, Failure> {
    let mut out = Vec::with_capacity(links.len());
    for link in links {
        let frame = usize::try_from(link.frame).map_err(|_| {
            Failure::Error(Error::Rows(format!(
                "place_frames align_links: frame index {} is negative",
                link.frame
            )))
        })?;
        let reference = usize::try_from(link.reference).map_err(|_| {
            Failure::Error(Error::Rows(format!(
                "place_frames align_links: reference frame index {} is negative",
                link.reference
            )))
        })?;
        out.push(native::DeclaredAlignLink {
            frame,
            reference,
            anchor: align_anchor_of(link.anchor.as_option())?,
            ref_anchor: align_anchor_of(link.ref_anchor.as_option())?,
        });
    }
    Ok(out)
}

/// The pin references of a declarations' message's `PinList`.
fn pin_refs_of(list: &message::PinList) -> Vec<PinRef> {
    list.pins
        .iter()
        .map(|p| PinRef {
            device: p.device.clone(),
            terminal: p.terminal.clone(),
            site: (!p.site.is_empty()).then(|| p.site.clone()),
        })
        .collect()
}

/// A set of pins of a declarations' message, its half as given, an
/// unknown one the whole row's.
fn pins_of(pins: Option<&message::PinSet>) -> Pins {
    let p = pins.cloned().unwrap_or_default();
    let filter = match &p.filter {
        Some(message::pin_set::Filter::Only(list)) => Some(PinFilter::Only(pin_refs_of(list))),
        Some(message::pin_set::Filter::Without(list)) => {
            Some(PinFilter::Without(pin_refs_of(list)))
        }
        Some(message::pin_set::Filter::OnlySites(list)) => {
            Some(PinFilter::OnlySites(list.sites.clone()))
        }
        Some(message::pin_set::Filter::WithoutSites(list)) => {
            Some(PinFilter::WithoutSites(list.sites.clone()))
        }
        None => None,
    };
    Pins {
        row: p.row,
        half: match p.half.as_known() {
            Some(message::pin_set::Half::LEFT) => Half::Left,
            Some(message::pin_set::Half::RIGHT) => Half::Right,
            _ => Half::Whole,
        },
        net: p.net,
        filter,
    }
}

/// A meet of a declarations' message, its pins' halves as given, an
/// unknown one the whole row's.
pub fn meet_of(meet: &message::Meet) -> Meet {
    Meet {
        a: pins_of(meet.a.as_option()),
        b: pins_of(meet.b.as_option()),
        source: meet.source.clone(),
    }
}

/// A line-up of a declarations' message, its pins' halves as given, an
/// unknown one the whole row's, as a meet's.
pub fn line_up_of(line_up: &message::LineUp) -> LineUp {
    LineUp {
        a: pins_of(line_up.a.as_option()),
        b: pins_of(line_up.b.as_option()),
        source: line_up.source.clone(),
    }
}

/// A list of pin references as its message holds it.
fn pin_list_message(pins: &[PinRef]) -> Box<message::PinList> {
    Box::new(message::PinList {
        pins: pins
            .iter()
            .map(|pin| message::PinRef {
                device: pin.device.clone(),
                terminal: pin.terminal.clone(),
                site: pin.site.clone().unwrap_or_default(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
}

/// A list of site keys as its message holds it.
fn site_list_message(sites: &[String]) -> Box<message::SiteList> {
    Box::new(message::SiteList {
        sites: sites.to_vec(),
        ..Default::default()
    })
}

/// A set of pins as its message holds it.
pub fn pins_message(p: &Pins) -> message::PinSet {
    let filter = p.filter.as_ref().map(|f| match f {
        PinFilter::Only(pins) => message::pin_set::Filter::Only(pin_list_message(pins)),
        PinFilter::Without(pins) => message::pin_set::Filter::Without(pin_list_message(pins)),
        PinFilter::OnlySites(sites) => {
            message::pin_set::Filter::OnlySites(site_list_message(sites))
        }
        PinFilter::WithoutSites(sites) => {
            message::pin_set::Filter::WithoutSites(site_list_message(sites))
        }
    });
    message::PinSet {
        row: p.row.clone(),
        half: match p.half {
            Half::Whole => message::pin_set::Half::WHOLE,
            Half::Left => message::pin_set::Half::LEFT,
            Half::Right => message::pin_set::Half::RIGHT,
        }
        .into(),
        net: p.net.clone(),
        filter,
        ..Default::default()
    }
}

/// A meet as its message holds it.
pub fn meet_message(meet: &Meet) -> message::Meet {
    message::Meet {
        a: MessageField::some(pins_message(&meet.a)),
        b: MessageField::some(pins_message(&meet.b)),
        source: meet.source.clone(),
        ..Default::default()
    }
}

/// A line-up as its message holds it.
pub fn line_up_message(line_up: &LineUp) -> message::LineUp {
    message::LineUp {
        a: MessageField::some(pins_message(&line_up.a)),
        b: MessageField::some(pins_message(&line_up.b)),
        source: line_up.source.clone(),
        ..Default::default()
    }
}

/// The row images of a frame's message (`DeclaredFrame.images`), as given.
pub fn images_of(frame: &message::DeclaredFrame) -> Vec<RowImage> {
    frame
        .images
        .iter()
        .map(|image| RowImage {
            a: image.a as usize,
            b: image.b as usize,
            across: image.across,
        })
        .collect()
}

/// A row image as its message holds it.
pub fn image_message(image: &RowImage) -> message::RowImage {
    let place = |k: usize| u32::try_from(k).expect("a row's place within 32 bits");
    message::RowImage {
        a: place(image.a),
        b: place(image.b),
        across: image.across,
        ..Default::default()
    }
}

/// The children's cells of a request, `libraries`, by the module that each
/// lays out (`Library.top`), the first of each, two alike one; and the
/// modules of which two differ, which only a row of cells that places one
/// refuses (`instances::Children`), as `Layout`'s lookup of a child's cell
/// does, so that a Library of a module that no row places is never checked.
fn cells_of(libraries: &[Library]) -> (BTreeMap<String, Library>, BTreeSet<String>) {
    let mut found: BTreeMap<String, Library> = BTreeMap::new();
    let mut differing = BTreeSet::new();
    for library in libraries {
        match found.get(&library.top) {
            Some(known) if known != library => {
                differing.insert(library.top.clone());
            }
            Some(_) => {}
            None => {
                found.insert(library.top.clone(), library.clone());
            }
        }
    }
    (found, differing)
}

/// What the rows of cells read of the request's subcells (`subcells`,
/// rows/placement.proto's `Subcell`), by name, each placed as the cell that
/// its own drawing drew: of each, an instance of `circuit`'s layout, named
/// as its part is, whose module is its cell's, `Library.top`, its ports
/// each joined to the layout's net of its name, added to `instances`; its
/// cells added to `cells`, by that top; and a module of that name, of its
/// ports, whose instances are those of `circuit` that its part owns, as
/// `circuit` joins them, added to `modules`, which the blocks that its cell
/// places are read through ([`instances::Children`]), the modules that
/// theirs name being `circuit`'s, which the request carries already. A
/// subcell named as an instance of `circuit` is or as another subcell,
/// whose cell is named as a module or another block's cells are, or whose
/// part owns an instance that `circuit` lacks, is refused, in the words of
/// the RowsError that the placement raises, so that no name of the
/// placement means two things.
fn subcells_of(
    given: &[message::Subcell],
    circuit: &Module,
    instances: &mut BTreeMap<String, Instance>,
    cells: &mut BTreeMap<String, Library>,
    modules: &mut BTreeMap<String, Module>,
) -> Result<BTreeMap<String, Subcell>, String> {
    let mut found: BTreeMap<String, Subcell> = BTreeMap::new();
    // The schematic's pairs, symmetric and mirrored, of which a subcell
    // draws one where it owns both members.
    let declared = crate::instances::declared_pairs(circuit);
    let ours: BTreeMap<&str, &Instance> = match &circuit.body {
        Some(module::Body::Netlist(netlist)) => netlist
            .instances
            .iter()
            .map(|i| (i.name.as_str(), i))
            .collect(),
        _ => BTreeMap::new(),
    };
    for subcell in given {
        let part = subcell.part.as_option().cloned().unwrap_or_default();
        let library = subcell.cells.as_option().cloned().unwrap_or_default();
        let name = part.name.clone();
        let top = library.top.clone();
        if name.is_empty() || top.is_empty() {
            return Err(format!(
                "a subcell of the request has no {}: give its part's name and its cells' top",
                if name.is_empty() {
                    "name"
                } else {
                    "cells' top"
                }
            ));
        }
        if instances.contains_key(&name) {
            let what = if found.contains_key(&name) {
                "another subcell"
            } else {
                "an instance of the schematic"
            };
            return Err(format!(
                "the subcell {name} is named as {what} is: a row of cells names each by its \
                 name, which can mean one of them alone"
            ));
        }
        if top == circuit.name || modules.contains_key(&top) || cells.contains_key(&top) {
            return Err(format!(
                "the cell of the subcell {name} is named {}, as a module or a block's cells \
                 are: a subcell's cell is named as no module is",
                quoted(&top)
            ));
        }
        let mut owned = Vec::with_capacity(part.instances.len());
        for instance in &part.instances {
            let Some(found) = ours.get(instance.as_str()) else {
                return Err(format!(
                    "the subcell {name} owns {}, which is no instance of the schematic",
                    quoted(instance)
                ));
            };
            owned.push((*found).clone());
        }
        instances.insert(
            name.clone(),
            Instance {
                name: name.clone(),
                module: top.clone(),
                connections: part
                    .ports
                    .iter()
                    .map(|port| circuit_rust_proto::ledare::Connection {
                        port: port.clone(),
                        net: port.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        );
        modules.insert(
            top.clone(),
            Module {
                name: top.clone(),
                ports: part
                    .ports
                    .iter()
                    .map(|port| circuit_rust_proto::ledare::Port {
                        name: port.clone(),
                        ..Default::default()
                    })
                    .collect(),
                body: Some(module::Body::Netlist(Box::new(
                    circuit_rust_proto::ledare::Netlist {
                        instances: owned,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        );
        cells.insert(top, library);
        let owns = |n: &String| part.devices.contains(n) || part.instances.contains(n);
        found.insert(
            name,
            Subcell {
                ports: part.ports.iter().cloned().collect(),
                axis: part.axis,
                paired: declared.iter().any(|(a, b)| owns(a) && owns(b)),
                member: declared.iter().any(|(a, b)| owns(a) || owns(b)),
                interface: subcell.interface.as_option().cloned(),
            },
        );
    }
    Ok(found)
}

/// A digest of what the rows are placed of but their gaps: `request`, its
/// stated gaps and the gaps found left out, in the bytes that it encodes to.
pub fn rows_digest(request: &message::PlaceRequest) -> (u64, u64) {
    let mut rows = request.clone();
    rows.again = MessageField::default();
    if let Some(declarations) = rows.declarations.as_option_mut() {
        declarations.gaps.clear();
        for frame in &mut declarations.frames {
            frame.gaps.clear();
        }
    }
    let mut digest = native::Digest::new();
    digest.write(&rows.encode_to_vec());
    digest.finish()
}

/// Refuse the declarations that Python's own constructors refuse, which a
/// message may hold where Python's values can't, with their words, in the
/// order in which a layout's code makes them: each frame's rows, top to
/// bottom, its gaps, then the frame (`Frame`), and the gaps between the
/// frames; a row of taps as `Taps` refuses it (a `DeclarationError`), a row
/// of resistors as `Resistors`, a row of a capacitor as `Capacitors`, a row
/// of capacitor units as `CapacitorUnits`, a row of cells as `Instances`, a gap at least a length below 0 as `AtLeast`
/// and a frame as `Frame` (each a `RowsError`); and a gap that a statement
/// states and the placement would refuse, at that statement
/// (`StatedGap.source`), in the placement's words, as the statement says
/// where to change it. A row of transistors `Transistors` refuses nothing of,
/// nor any other item: the placement's checks refuse them, as they refuse
/// Python's.
fn declared(declarations: &message::Declarations) -> Result<(), Failure> {
    let rows_only = rows_of(declarations).is_some();
    for frame in &declarations.frames {
        if frame.other {
            continue;
        }
        let rows: Vec<Native> = frame.rows.iter().map(native_of).collect();
        for row in &rows {
            declared_row(row)?;
        }
        gaps_declared(&frame.gaps)?;
        let what = if rows_only {
            "place_rows".to_string()
        } else {
            format!("frame {}", quoted(&frame.name))
        };
        stated_gaps(&frame.gaps, &rows, &what)?;
        if !rows_only {
            let name = Value::Str(frame.name.clone());
            declarations::check_frame(&name, frame.rows.len()).map_err(|wrong| {
                let call = declarations::frame_call(&name);
                Failure::Error(Error::Rows(format!("{call}: {wrong}")))
            })?;
        }
    }
    gaps_declared(&declarations.gaps)?;
    let frames: Vec<&message::DeclaredFrame> = declarations.frames.iter().collect();
    if declarations.gaps.len() + 1 == frames.len() {
        for (k, gap) in declarations.gaps.iter().enumerate() {
            let stated = gap_of(gap);
            if !gap.source.is_empty() && stated.wrong() {
                let words = native::wrong_frame_gap(&frames[k].name, &frames[k + 1].name, &stated);
                return Err(at_statement(gap, &words));
            }
        }
    }
    Ok(())
}

/// Refuse a frame's gap between its rows `rows` that a statement states
/// (`StatedGap.source`) and that the placement would refuse, at that
/// statement, in the placement's words (`native::wrong_gap`), `what`
/// naming the frame's call: where the placement refuses a gap that no
/// statement states, it names the row above it.
fn stated_gaps(gaps: &[message::StatedGap], rows: &[Native], what: &str) -> Result<(), Failure> {
    if gaps.len() + 1 != rows.len() {
        return Ok(());
    }
    for (k, gap) in gaps.iter().enumerate() {
        let stated = gap_of(gap);
        if !gap.source.is_empty() && stated.wrong() {
            return Err(at_statement(
                gap,
                &native::wrong_gap(what, rows, k, &stated),
            ));
        }
    }
    Ok(())
}

/// The refusal `words` of `gap` after where it is stated, its statement's
/// file and line, as a row's refusal stands after its source.
fn at_statement(gap: &message::StatedGap, words: &str) -> Failure {
    let source = (!gap.source.is_empty()).then(|| gap.source.clone());
    Failure::Error(Error::Rows(declarations::located(&source, words)))
}

/// Refuse a row that its Python class's constructor refuses.
pub(crate) fn declared_row(row: &Native) -> Result<(), Failure> {
    let refused = |words: String| Failure::Error(Error::Rows(words));
    match row {
        Native::Cell(CellRow::Taps(taps)) => declarations::check_taps(taps).map_err(|wrong| {
            let code = declarations::taps_repr(taps);
            Failure::Declaration(declarations::located(
                &taps.source,
                &format!("{code}: {wrong}"),
            ))
        }),
        Native::Resistors(r) => declarations::check_resistors(r).map_err(|wrong| {
            let code = declarations::resistors_repr(r);
            refused(declarations::located(
                &r.source,
                &format!("{code}: {wrong}"),
            ))
        }),
        Native::Capacitors(c) => declarations::check_capacitors(c).map_err(|wrong| {
            let code = declarations::capacitors_repr(c);
            refused(declarations::located(
                &c.source,
                &format!("{code}: {wrong}"),
            ))
        }),
        Native::CapacitorUnits(u) => declarations::check_capacitor_units(u).map_err(|wrong| {
            let code = declarations::capacitor_units_repr(u);
            refused(declarations::located(
                &u.source,
                &format!("{code}: {wrong}"),
            ))
        }),
        Native::Diodes(d) => declarations::check_diodes(d).map_err(|wrong| {
            let code = declarations::diodes_repr(d);
            refused(declarations::located(
                &d.source,
                &format!("{code}: {wrong}"),
            ))
        }),
        Native::Instances(i) => declarations::check_instances(i).map_err(|wrong| {
            let code = declarations::instances_repr(i);
            refused(declarations::located(
                &i.source,
                &format!("{code}: {wrong}"),
            ))
        }),
        Native::Cell(CellRow::Transistors(_)) | Native::Other(_) => Ok(()),
    }
}

/// Refuse a gap at least a length below 0, as `AtLeast` refuses it, at
/// its statement where one states it (`StatedGap.source`).
fn gaps_declared(gaps: &[message::StatedGap]) -> Result<(), Failure> {
    for gap in gaps {
        if let StatedGap::AtLeast(nm) = gap_of(gap) {
            Gap::at_least(nm).map_err(|words| at_statement(gap, &words))?;
        }
    }
    Ok(())
}

/// The first frame of `declarations`, from the left, whose tap rows stand
/// on nets that `circuit`, the block's module, hasn't, refused as that
/// frame's rows' problems (`checking::unknown_nets`), each at its row, by
/// the frame's name and its place, as [`native::place_frames`] refuses a
/// frame's: of every front end's rows, as each places them by [`place`],
/// a subcell's of the block's module, as its other checks read it.
fn nets_known(declarations: &message::Declarations, circuit: &Module) -> Result<(), Failure> {
    for (index, frame) in declarations.frames.iter().enumerate() {
        if frame.other {
            continue;
        }
        let rows: Vec<CellRow> = frame
            .rows
            .iter()
            .filter_map(|row| match native_of(row) {
                Native::Cell(cell) => Some(cell),
                _ => None,
            })
            .collect();
        let problems = crate::checking::unknown_nets(&rows, circuit);
        if !problems.is_empty() {
            return Err(Failure::Problems {
                problems,
                frame: frame.name.clone(),
                index,
            });
        }
    }
    Ok(())
}

/// `place_rows`'s rows: the one frame of no name, where there is no other.
fn rows_of(declarations: &message::Declarations) -> Option<&message::DeclaredFrame> {
    match declarations.frames.as_slice() {
        [frame] if frame.name.is_empty() && !frame.other && declarations.align.is_unset() => {
            Some(frame)
        }
        _ => None,
    }
}

/// A module's MOSFETs, PDK resistors, PDK capacitors and PDK diodes, by
/// name ([`circuit_of`]).
type CircuitDevices = (
    Devices,
    BTreeMap<String, Resistor>,
    BTreeMap<String, Capacitor>,
    BTreeMap<String, Diode>,
);

/// The module's PDK capacitors, by name, as the rows read them
/// ([`circuit_of`]): for a test that draws a unit of one as a row of
/// capacitor units draws it.
pub fn capacitors_of(circuit: &Module) -> BTreeMap<String, Capacitor> {
    circuit_of(circuit).2
}

/// The module's MOSFETs, PDK resistors, PDK capacitors and PDK diodes, by
/// name.
fn circuit_of(circuit: &Module) -> CircuitDevices {
    let (mut devices, mut resistors, mut capacitors, mut diodes) = (
        Devices::new(),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    let Some(module::Body::Netlist(netlist)) = &circuit.body else {
        return (devices, resistors, capacitors, diodes);
    };
    for d in &netlist.devices {
        match &d.kind {
            Some(device::Kind::Mosfet(m)) => {
                devices.insert(d.name.clone(), (**m).clone());
            }
            Some(device::Kind::PdkResistor(r)) => {
                resistors.insert(
                    d.name.clone(),
                    Resistor {
                        a: r.a.clone(),
                        b: r.b.clone(),
                        body: r.body.clone(),
                        cell: r.cell.clone(),
                        width: r.width_nm,
                        length: r.length_nm,
                        multiplier: i64::from(r.multiplier),
                    },
                );
            }
            Some(device::Kind::PdkCapacitor(c)) => {
                capacitors.insert(
                    d.name.clone(),
                    Capacitor {
                        a: c.a.clone(),
                        b: c.b.clone(),
                        cell: c.cell.clone(),
                        width: c.width_nm,
                        length: c.length_nm,
                        multiplier: i64::from(c.multiplier),
                    },
                );
            }
            Some(device::Kind::PdkDiode(diode)) => {
                diodes.insert(
                    d.name.clone(),
                    Diode {
                        a: diode.a.clone(),
                        c: diode.c.clone(),
                        cell: diode.cell.clone(),
                        width: diode.width_nm,
                        length: diode.length_nm,
                    },
                );
            }
            Some(
                device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::VoltageSource(_)
                | device::Kind::CurrentSource(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_)
                | device::Kind::Switch(_),
            )
            | None => {}
        }
    }
    (devices, resistors, capacitors, diodes)
}

/// A value as Python gave it; unset, None.
pub fn value_of(found: Option<&message::Value>) -> Value {
    use message::value::Value as V;
    let Some(found) = found else {
        return Value::None;
    };
    match &found.value {
        None => Value::None,
        Some(V::Bool(b)) => Value::Bool(*b),
        Some(V::Int(n)) => Value::Int(*n),
        Some(V::Str(s)) => Value::Str(s.clone()),
        Some(V::Tuple(items)) => {
            Value::Tuple(items.items.iter().map(|i| value_of(Some(i))).collect())
        }
        Some(V::List(items)) => {
            Value::List(items.items.iter().map(|i| value_of(Some(i))).collect())
        }
        Some(V::Other(o)) => Value::Other {
            repr: o.repr.clone(),
            truthy: o.truthy,
            zero: o.zero,
            one: o.one,
            int: o.int,
        },
    }
}

/// `value` as its message.
pub fn value_message(value: &Value) -> message::Value {
    use message::value::Value as V;
    let values = |items: &[Value]| message::Values {
        items: items.iter().map(value_message).collect(),
        ..Default::default()
    };
    message::Value {
        value: match value {
            Value::None => None,
            Value::Bool(b) => Some(V::Bool(*b)),
            Value::Int(n) => Some(V::Int(*n)),
            Value::Str(s) => Some(V::Str(s.clone())),
            Value::Tuple(items) => Some(V::Tuple(Box::new(values(items)))),
            Value::List(items) => Some(V::List(Box::new(values(items)))),
            Value::Other {
                repr,
                truthy,
                zero,
                one,
                int,
            } => Some(V::Other(Box::new(message::Other {
                repr: repr.clone(),
                truthy: *truthy,
                zero: *zero,
                one: *one,
                int: *int,
                ..Default::default()
            }))),
        },
        ..Default::default()
    }
}

fn gap_of(gap: &message::StatedGap) -> StatedGap {
    use message::stated_gap::Gap as G;
    match &gap.gap {
        Some(G::Nm(nm)) => StatedGap::Nm(*nm),
        Some(G::AtLeast(nm)) => StatedGap::AtLeast(*nm),
        Some(G::Other(value)) => StatedGap::Other(value_of(Some(value))),
        None => StatedGap::Other(Value::None),
    }
}

/// A gap as stated, as its message.
pub fn gap_message(gap: &StatedGap) -> message::StatedGap {
    use message::stated_gap::Gap as G;
    message::StatedGap {
        gap: Some(match gap {
            StatedGap::Nm(nm) => G::Nm(*nm),
            StatedGap::AtLeast(nm) => G::AtLeast(*nm),
            StatedGap::Other(value) => G::Other(Box::new(value_message(value))),
        }),
        ..Default::default()
    }
}

fn names_of(
    names: &MessageField<message::Names, buffa::Inline<message::Names>>,
) -> Option<Vec<String>> {
    names.as_option().map(|n| n.names.clone())
}

fn names_message(
    names: &Option<Vec<String>>,
) -> MessageField<message::Names, buffa::Inline<message::Names>> {
    match names {
        Some(names) => MessageField::some(message::Names {
            names: names.clone(),
            ..Default::default()
        }),
        None => MessageField::default(),
    }
}

/// A row's declaration of its message.
pub fn native_of(row: &message::DeclaredRow) -> Native {
    use message::declared_row::Row as R;
    match &row.row {
        Some(R::Transistors(t)) => Native::Cell(CellRow::Transistors(Transistors {
            name: t.name.clone(),
            left: t.left.clone(),
            right: names_of(&t.right),
            marks: t.marks.clone(),
            sd: value_of(t.sd.as_option()),
            dummies: value_of(t.dummies.as_option()),
            butted: value_of(t.butted.as_option()),
            source: t.source.clone(),
        })),
        Some(R::Taps(t)) => Native::Cell(CellRow::Taps(Taps {
            name: t.name.clone(),
            net: t.net.clone(),
            rail_width: value_of(t.rail_width.as_option()),
            contact_rows: value_of(t.contact_rows.as_option()),
            width: value_of(t.width.as_option()),
            ring: t.ring.clone(),
            around: t.around.clone(),
            source: t.source.clone(),
        })),
        Some(R::Resistors(r)) => Native::Resistors(Resistors {
            left: r.left.clone(),
            right: names_of(&r.right),
            name: value_of(r.name.as_option()),
            tap: value_of(r.tap.as_option()),
            flipped: value_of(r.flipped.as_option()),
            flipped_names: r.flipped_names.clone(),
            turned: turns_of(&r.turned),
            source: r.source.clone(),
        }),
        Some(R::Capacitors(c)) => Native::Capacitors(Capacitors {
            names: c.names.clone(),
            name: value_of(c.name.as_option()),
            contacts: value_of(c.contacts.as_option()),
            turned: turns_of(&c.turned),
            source: c.source.clone(),
        }),
        Some(R::CapacitorUnits(u)) => Native::CapacitorUnits(CapacitorUnits {
            places: u.places.clone(),
            right: names_of(&u.right),
            name: value_of(u.name.as_option()),
            legs: value_of(u.legs.as_option()),
            turned: turns_of(&u.turned),
            source: u.source.clone(),
        }),
        Some(R::Diodes(d)) => Native::Diodes(Diodes {
            names: d.names.clone(),
            name: value_of(d.name.as_option()),
            source: d.source.clone(),
        }),
        Some(R::Instances(i)) => Native::Instances(Instances {
            left: i.left.clone(),
            right: names_of(&i.right),
            name: value_of(i.name.as_option()),
            mirrored: i.mirrored.clone(),
            turned: turns_of(&i.turned),
            source: i.source.clone(),
        }),
        Some(R::Other(name)) => Native::Other(value_of(Some(name))),
        None => Native::Other(Value::None),
    }
}

/// A row's declaration as its message.
pub fn row_message(row: &Native) -> message::DeclaredRow {
    use message::declared_row::Row as R;
    let value = |v: &Value| MessageField::some(value_message(v));
    message::DeclaredRow {
        row: Some(match row {
            Native::Cell(CellRow::Transistors(t)) => {
                R::Transistors(Box::new(message::Transistors {
                    name: t.name.clone(),
                    left: t.left.clone(),
                    right: names_message(&t.right),
                    marks: t.marks.clone(),
                    sd: value(&t.sd),
                    dummies: value(&t.dummies),
                    butted: value(&t.butted),
                    source: t.source.clone(),
                    ..Default::default()
                }))
            }
            Native::Cell(CellRow::Taps(t)) => R::Taps(Box::new(message::Taps {
                name: t.name.clone(),
                net: t.net.clone(),
                rail_width: value(&t.rail_width),
                contact_rows: value(&t.contact_rows),
                width: value(&t.width),
                ring: t.ring.clone(),
                around: t.around.clone(),
                source: t.source.clone(),
                ..Default::default()
            })),
            Native::Resistors(r) => R::Resistors(Box::new(message::Resistors {
                left: r.left.clone(),
                right: names_message(&r.right),
                name: value(&r.name),
                tap: value(&r.tap),
                flipped: value(&r.flipped),
                flipped_names: r.flipped_names.clone(),
                turned: turns_message(&r.turned),
                source: r.source.clone(),
                ..Default::default()
            })),
            Native::Capacitors(c) => R::Capacitors(Box::new(message::Capacitors {
                names: c.names.clone(),
                name: value(&c.name),
                contacts: value(&c.contacts),
                turned: turns_message(&c.turned),
                source: c.source.clone(),
                ..Default::default()
            })),
            Native::CapacitorUnits(u) => R::CapacitorUnits(Box::new(message::CapacitorUnits {
                places: u.places.clone(),
                right: names_message(&u.right),
                name: value(&u.name),
                legs: value(&u.legs),
                turned: turns_message(&u.turned),
                source: u.source.clone(),
                ..Default::default()
            })),
            Native::Diodes(d) => R::Diodes(Box::new(message::Diodes {
                names: d.names.clone(),
                name: value(&d.name),
                source: d.source.clone(),
                ..Default::default()
            })),
            Native::Instances(i) => R::Instances(Box::new(message::Instances {
                left: i.left.clone(),
                right: names_message(&i.right),
                name: value(&i.name),
                mirrored: i.mirrored.clone(),
                turned: turns_message(&i.turned),
                source: i.source.clone(),
                ..Default::default()
            })),
            Native::Other(name) => R::Other(Box::new(value_message(name))),
        }),
        ..Default::default()
    }
}

/// A strip's, a plate's or a channel's record with its device, as
/// placement.proto's `Placed` carries it (cell.proto's `DeviceRect`).
fn unit_message(u: &devices::Unit) -> DeviceRect {
    DeviceRect {
        device: u.device.clone(),
        rect: rect_message(&u.rect),
        ..Default::default()
    }
}

fn rect_message(r: &Rect) -> MessageField<RectMessage, buffa::Inline<RectMessage>> {
    MessageField::some(rect_view(r))
}

/// `r` as a repeated field holds it.
fn rect_view(r: &Rect) -> RectMessage {
    RectMessage {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

fn shape_message(s: &Shape) -> ShapeMessage {
    ShapeMessage {
        layer: s.layer.clone(),
        net: s.net.clone(),
        rect: rect_message(&s.rect),
        ..Default::default()
    }
}

fn gap_view(gap: &Gap) -> view::Gap {
    view::Gap {
        gap: Some(match gap {
            Gap::Pinned(nm) => view::gap::Gap::Nm(*nm),
            Gap::AtLeast(nm) => view::gap::Gap::AtLeast(*nm),
        }),
        ..Default::default()
    }
}

fn reach_view(r: &placed::Reach) -> view::Reach {
    view::Reach {
        lower: r.lower.clone(),
        upper: r.upper.clone(),
        most: r.most,
        reason: r.reason.clone(),
        ..Default::default()
    }
}

fn contact_view(c: &native::Contact) -> view::Contact {
    use view::contact::Kind;
    view::Contact {
        name: c.name.clone(),
        shape: MessageField::some(shape_message(&c.shape)),
        region: rect_message(&c.region),
        kind: EnumValue::from(match c.kind {
            "gate" => Kind::GATE,
            "sd" => Kind::SD,
            "rail" => Kind::RAIL,
            _ => Kind::TERMINAL,
        }),
        up: c.up,
        matched: c.matched,
        upright: c.upright,
        no_cuts: c
            .no_cuts
            .iter()
            .map(|(cut, why)| view::NoCut {
                cut: cut.clone(),
                why: why.clone(),
                ..Default::default()
            })
            .collect(),
        scope: c.scope.clone(),
        device: c.device.clone(),
        terminal: c.terminal.clone(),
        site_key: c.site_key.clone(),
        optional_site: c.optional_site,
        site_region: match &c.site_region {
            Some(r) if c.checked_site => MessageField::some(r.to_proto()),
            _ => MessageField::default(),
        },
        site_orientation: EnumValue::from(if c.checked_site {
            c.site_orientation
        } else {
            Axis::AXIS_UNSPECIFIED
        }),
        checked_site: c.checked_site,
        site_designated_rect: match c.site_designated_rect {
            Some(r) if c.checked_site => rect_message(&r),
            _ => MessageField::default(),
        },
        site_origins: if c.checked_site {
            c.site_origins.clone()
        } else {
            Vec::new()
        },
        site_designated_orientation: EnumValue::from(if c.checked_site {
            c.site_designated_orientation
        } else {
            Axis::AXIS_UNSPECIFIED
        }),
        site_mating_ends: if c.checked_site {
            c.site_mating_ends.clone()
        } else {
            Vec::new()
        },
        ..Default::default()
    }
}

/// The shared regions that row `r` draws without a contact, as the placed
/// rows carry them (placed.proto's `Row.uncontacted`): none but a row of
/// transistors'.
fn uncontacted_view(r: &native::Row) -> Vec<view::Uncontacted> {
    let Some(plan) = &r.plan else {
        return Vec::new();
    };
    crate::uncontacted::regions(plan)
        .into_iter()
        .map(|region| view::Uncontacted {
            net: region.net,
            left: region.left,
            right: region.right,
            image: region.image,
            ..Default::default()
        })
        .collect()
}

/// The placement as the result's message: the lowering's rows, every shape
/// that a mapping keys by its index among the rows' shapes, and what only
/// the caller reads.
fn placed_message(p: &Placement) -> message::Placed {
    use view::object::Role;
    // The first index of each shape among the rows' shapes.
    let mut index: std::collections::HashMap<(&str, Rect, &str), i32> =
        std::collections::HashMap::new();
    for (i, s) in p.shapes.iter().enumerate() {
        index
            .entry((s.layer.as_str(), s.rect, s.net.as_str()))
            .or_insert(i32::try_from(i).expect("shapes within 32 bits"));
    }
    let at = |s: &Shape| -> i32 {
        *index
            .get(&(s.layer.as_str(), s.rect, s.net.as_str()))
            .expect("a keyed shape among the rows' shapes")
    };
    // Each object's role and net, as the lowering's records read them.
    let mut roles: BTreeMap<String, (Role, String)> = BTreeMap::new();
    for r in &p.rows {
        roles.insert(format!("row.{}", r.name), (Role::BOUND, String::new()));
        if let Some(rail) = &r.rail {
            roles.insert(
                format!("native.{}", rail.name),
                (Role::RAIL, rail.shape.net.clone()),
            );
        }
        for c in &r.contacts {
            roles.insert(
                format!("native.{}", c.name),
                (Role::SUPPORT, c.shape.net.clone()),
            );
        }
        for (name, net) in &r.metal {
            roles.insert(name.clone(), (Role::METAL, net.clone()));
        }
    }
    let rows = view::Rows {
        rows: p
            .rows
            .iter()
            .map(|r| view::Row {
                name: r.name.clone(),
                offset: r.offset,
                envelope: rect_message(&r.envelope),
                frame: r.frame.clone(),
                rail: match &r.rail {
                    Some(c) => MessageField::some(contact_view(c)),
                    None => MessageField::default(),
                },
                contacts: r.contacts.iter().map(contact_view).collect(),
                clearance: r.clearance,
                uncontacted: uncontacted_view(r),
                markers: r.markers.clone(),
                placed_instances: r
                    .placed_instances
                    .iter()
                    .map(|inst| view::PlacedInstance {
                        instance: inst.instance.clone(),
                        checked: true,
                        is_subcell: inst.is_subcell,
                        landmarks: inst
                            .landmarks
                            .iter()
                            .map(|lm| view::PlacedLandmark {
                                name: lm.name.clone(),
                                axis: EnumValue::from(lm.axis),
                                coordinate_quarter_nm: lm.coordinate_quarter_nm,
                                ..Default::default()
                            })
                            .collect(),
                        ports: inst
                            .ports
                            .iter()
                            .map(|p| view::PlacedPort {
                                name: p.name.clone(),
                                parent_net: p.net.clone(),
                                single_unnamed_site: p.single_unnamed_site,
                                contacts: p
                                    .site_keys
                                    .iter()
                                    .map(|key| {
                                        if key.is_empty() {
                                            format!("{}.{}.{}", r.name, inst.instance, p.name)
                                        } else {
                                            format!(
                                                "{}.{}.{}.{}",
                                                r.name, inst.instance, p.name, key
                                            )
                                        }
                                    })
                                    .collect(),
                                whole_forward: match &p.whole_forward {
                                    Some(wf) => MessageField::some(wf.clone()),
                                    None => MessageField::default(),
                                },
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    })
                    .collect(),
                subcell_twice_axis_y: r.subcell_twice_axis_y,
                ..Default::default()
            })
            .collect(),
        frames: p
            .frames
            .iter()
            .map(|f| view::Frame {
                name: f.name.clone(),
                rows: f.rows.clone(),
                offset: f.offset,
                envelope: rect_message(&f.envelope),
                extent: rect_message(&f.extent),
                shapes: f.shapes.iter().map(shape_message).collect(),
                cells: (p.rows.iter())
                    .filter(|r| r.frame == f.name && matches!(r.declaration, Native::Instances(_)))
                    .map(|r| r.name.clone())
                    .collect(),
                fill_markers: (f.markers.iter())
                    .map(|(s, group)| view::FillMarker {
                        layer: s.layer.clone(),
                        rect: rect_message(&s.rect),
                        group: u32::try_from(*group).unwrap_or(u32::MAX),
                        ..Default::default()
                    })
                    .collect(),
                bridges: (f.bridges.iter())
                    .map(|b| view::FillBridge {
                        layer: b.layer.clone(),
                        rect: rect_message(&b.rect),
                        group: u32::try_from(b.group).unwrap_or(u32::MAX),
                        row: b.row.clone(),
                        ..Default::default()
                    })
                    .collect(),
                device_class: f.device_class.clone(),
                ..Default::default()
            })
            .collect(),
        pins: p
            .pins
            .entries
            .iter()
            .map(|(name, s)| view::Pin {
                name: name.clone(),
                shape: MessageField::some(shape_message(s)),
                ..Default::default()
            })
            .collect(),
        objects: p
            .objects
            .entries
            .iter()
            .map(|(name, rect)| {
                let (role, net) = roles
                    .get(name)
                    .cloned()
                    .unwrap_or((Role::NONE, String::new()));
                view::Object {
                    name: name.clone(),
                    rect: rect_message(rect),
                    layers: p.object_layers.get(name).cloned().unwrap_or_default(),
                    spaces: p
                        .object_spaces
                        .get(name)
                        .map(|by| {
                            by.iter()
                                .map(|(layer, nm)| view::Space {
                                    layer: layer.clone(),
                                    nm: *nm,
                                    ..Default::default()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    crosses: p
                        .object_crosses
                        .get(name)
                        .map(|by| {
                            by.iter()
                                .map(|(layer, other, nm)| view::Cross {
                                    layer: layer.clone(),
                                    other: other.clone(),
                                    nm: *nm,
                                    ..Default::default()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    net_spaces: p
                        .object_net_spaces
                        .get(name)
                        .map(|by| {
                            by.iter()
                                .map(|(layer, nm)| view::Space {
                                    layer: layer.clone(),
                                    nm: *nm,
                                    ..Default::default()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    cells: p
                        .object_cells
                        .get(name)
                        .map(|cells| {
                            cells
                                .iter()
                                .map(|(instance, r)| view::RowCell {
                                    instance: instance.clone(),
                                    rect: rect_message(r),
                                    ..Default::default()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    row: p.anchors.get(name).cloned().unwrap_or_default(),
                    role: EnumValue::from(role),
                    net,
                    no_layers: p.no_layers.contains(name),
                    ..Default::default()
                }
            })
            .collect(),
        anchors: p
            .anchors
            .entries
            .iter()
            .map(|(name, row)| view::Anchor {
                name: name.clone(),
                row: row.clone(),
                ..Default::default()
            })
            .collect(),
        owners: p
            .owners
            .entries
            .iter()
            .map(|(s, row)| view::Owner {
                shape: at(s),
                row: row.clone(),
                ..Default::default()
            })
            .collect(),
        edges: p
            .edges
            .entries
            .iter()
            .map(|(s, ((low, bottom), (high, top)))| view::Edges {
                shape: at(s),
                bottom: MessageField::some(view::Edge {
                    row: low.clone(),
                    above: *bottom,
                    ..Default::default()
                }),
                top: MessageField::some(view::Edge {
                    row: high.clone(),
                    above: *top,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect(),
        reaches: p.reaches.iter().map(reach_view).collect(),
        stepped: p
            .stepped
            .iter()
            .map(|s| view::Stepped {
                row: s.row.clone(),
                steps: s
                    .steps
                    .iter()
                    .map(|step| view::StepReach {
                        limit: step.limit,
                        reach: MessageField::some(reach_view(&step.reach)),
                        apart: step
                            .apart
                            .iter()
                            .map(|a| view::Apart {
                                lower: a.lower.clone(),
                                upper: a.upper.clone(),
                                least: a.least,
                                reason: a.reason.clone(),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        least: p.least.clone(),
        beyond: p
            .beyond
            .iter()
            .map(|a| view::Apart {
                lower: a.lower.clone(),
                upper: a.upper.clone(),
                least: a.least,
                reason: a.reason.clone(),
                ..Default::default()
            })
            .collect(),
        marker_bounds: p
            .marker_bounds
            .iter()
            .map(|a| view::Apart {
                lower: a.lower.clone(),
                upper: a.upper.clone(),
                least: a.least,
                reason: a.reason.clone(),
                ..Default::default()
            })
            .collect(),
        viewed: p
            .viewed
            .entries
            .iter()
            .map(|(s, rows)| view::Viewed {
                shape: at(s),
                rows: rows.clone(),
                ..Default::default()
            })
            .collect(),
        stated: p.stated.iter().map(gap_view).collect(),
        frame_gaps: p.frame_gaps.iter().map(gap_view).collect(),
        align: match &p.align {
            None => MessageField::default(),
            Some(align) => MessageField::some(view::Align {
                align: Some(match align {
                    Align::Top => view::align::Align::Side(EnumValue::from(view::align::Side::TOP)),
                    Align::Bottom => {
                        view::align::Align::Side(EnumValue::from(view::align::Side::BOTTOM))
                    }
                    Align::Named(names) => view::align::Align::Rows(Box::new(view::align::Named {
                        rows: names.clone(),
                        ..Default::default()
                    })),
                    Align::Links(links) => {
                        view::align::Align::Links(Box::new(view::align::Links {
                            links: links
                                .iter()
                                .map(|link| view::align::Link {
                                    frame: i32::try_from(link.frame)
                                        .expect("frames within 32 bits"),
                                    reference: i32::try_from(link.reference)
                                        .expect("frames within 32 bits"),
                                    row: link.row.clone(),
                                    ref_row: link.ref_row.clone(),
                                    ..Default::default()
                                })
                                .collect(),
                            ..Default::default()
                        }))
                    }
                }),
                ..Default::default()
            }),
        },
        shapes: p.shapes.iter().map(shape_message).collect(),
        matched_groups: p
            .matched_groups
            .iter()
            .map(|g| view::MatchedGroup {
                group: g.group.clone(),
                members: g.members.clone(),
                no_unrelated_conductors: g.no_unrelated_conductors,
                equal_metal_coverage: g.equal_metal_coverage,
                held: g
                    .held
                    .iter()
                    .map(|m| view::MatchedMember {
                        member: m.member.clone(),
                        nets: m.nets.clone(),
                        instance: m.instance.clone(),
                        row: m.row.clone(),
                        channels: m.channels.iter().map(rect_view).collect(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        placed_channels: p
            .placed_channels
            .iter()
            .map(|c| view::PlacedChannels {
                instance: c.instance.clone(),
                row: c.row.clone(),
                channels: c.channels.iter().map(rect_view).collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let counts = |by: &native::ByName<i64>| -> Vec<message::Count> {
        by.entries
            .iter()
            .map(|(name, count)| message::Count {
                name: name.clone(),
                count: *count,
                ..Default::default()
            })
            .collect()
    };
    message::Placed {
        rows: MessageField::some(rows),
        placed_rows: p
            .rows
            .iter()
            .map(|r| message::PlacedRow {
                active: rect_message(&r.active),
                nets: r.nets.iter().cloned().collect(),
                tap_distance: match &r.tap_distance {
                    None => MessageField::default(),
                    Some(t) => MessageField::some(message::TapDistance {
                        distance: t.furthest.distance,
                        x: t.furthest.x,
                        y: t.furthest.y,
                        tolerance: t.furthest.tolerance,
                        limit: t.limit,
                        taps: t.taps.clone(),
                        ..Default::default()
                    }),
                },
                metal: r
                    .metal
                    .iter()
                    .map(|(object, net)| message::Metal {
                        object: object.clone(),
                        net: net.clone(),
                        ..Default::default()
                    })
                    .collect(),
                plan: match &r.plan {
                    None => MessageField::default(),
                    Some(plan) => {
                        let groups =
                            |groups: &[devices::mos::Group]| -> Vec<message::PlannedGroup> {
                                groups
                                    .iter()
                                    .map(|g| message::PlannedGroup {
                                        device: g.device.clone(),
                                        fingers: g.fingers,
                                        flipped: g.flipped,
                                        matched: g.matched,
                                        ..Default::default()
                                    })
                                    .collect()
                            };
                        MessageField::some(message::Plan {
                            groups: groups(&plan.groups),
                            symmetric: plan.symmetric,
                            images: groups(&plan.images),
                            up: plan.up,
                            dummies: plan.dummies,
                            butted: plan.butted,
                            marks: plan.marks.clone(),
                            uncontacted: plan.uncontacted.iter().map(|&join| join as u32).collect(),
                            ..Default::default()
                        })
                    }
                },
                placements: r
                    .placements
                    .iter()
                    .map(|p| PlacementMessage {
                        name: p.name.clone(),
                        cell: p.cell.clone(),
                        x: p.transform.x,
                        y: p.transform.y,
                        rotation: p.transform.rotation,
                        mirror: p.transform.mirror,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        rings: p
            .rings
            .iter()
            .zip(&p.ring_shapes)
            .map(|(r, &start)| message::Ring {
                name: r.name.clone(),
                net: r.net.clone(),
                kind: r.kind.clone(),
                top: r.taps.0.clone(),
                bottom: r.taps.1.clone(),
                rows: r.rows.clone(),
                left: rect_message(&r.columns.0),
                right: rect_message(&r.columns.1),
                shapes: (start..start + r.shapes.len())
                    .map(|i| i32::try_from(i).expect("shapes within 32 bits"))
                    .collect(),
                around: r.around.clone(),
                ..Default::default()
            })
            .collect(),
        fingers: counts(&p.fingers),
        strips: counts(&p.strips),
        plates: counts(&p.plates),
        diodes: counts(&p.diodes),
        sized_cuts: p
            .sized
            .iter()
            .map(|s| SizedCut {
                device: s.device.clone(),
                terminal: s.terminal.clone(),
                cut: MessageField::some(shape_message(&s.cut)),
                ..Default::default()
            })
            .collect(),
        head_cuts: p
            .head_cuts
            .iter()
            .map(|(head, cut)| NamedCut {
                via: head.clone(),
                cut: MessageField::some(shape_message(cut)),
                head: true,
                ..Default::default()
            })
            .collect(),
        passives: p.units.iter().map(unit_message).collect(),
        finger_units: p.finger_units.iter().map(unit_message).collect(),
        dummies: p.dummies.clone(),
        description: p.description.clone(),
        ..Default::default()
    }
}

/// Converts one frame's row problems into their wire messages, attaching
/// each row's source from `request`.
fn frame_problems_messages(
    request: &message::PlaceRequest,
    problems: Vec<crate::checking::Problem>,
    index: usize,
) -> Vec<message::Problem> {
    // The frame's rows of transistors and taps, whose sources a problem's
    // path names.
    let sources: Vec<Option<String>> = request
        .declarations
        .as_option()
        .and_then(|d| d.frames.get(index))
        .map(|f| {
            f.rows
                .iter()
                .filter_map(|r| match &r.row {
                    Some(message::declared_row::Row::Transistors(t)) => Some(t.source.clone()),
                    Some(message::declared_row::Row::Taps(t)) => Some(t.source.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    problems
        .into_iter()
        .map(|p| {
            let source = row_index(&p.path)
                .and_then(|k| sources.get(k).cloned())
                .flatten();
            message::Problem {
                path: p.path,
                wrong: p.wrong,
                valid: p.valid,
                source,
                ..Default::default()
            }
        })
        .collect()
}

/// Why the rows can't be placed, as the result's message.
fn problems(request: &message::PlaceRequest, failure: Failure) -> message::Problems {
    use message::failure::Kind;
    match failure {
        Failure::Problems {
            problems,
            frame,
            index,
        } => message::Problems {
            problems: frame_problems_messages(request, problems, index),
            frame,
            index: i32::try_from(index).expect("frames within 32 bits"),
            ..Default::default()
        },
        Failure::FramesProblems(mut frames) => {
            if frames.len() == 1 {
                let one = frames.pop().expect("one frame with problems");
                return message::Problems {
                    problems: frame_problems_messages(request, one.problems, one.index),
                    frame: one.frame,
                    index: i32::try_from(one.index).expect("frames within 32 bits"),
                    ..Default::default()
                };
            }
            message::Problems {
                frames: frames
                    .into_iter()
                    .map(|f| message::FrameProblems {
                        problems: frame_problems_messages(request, f.problems, f.index),
                        frame: f.frame,
                        index: i32::try_from(f.index).expect("frames within 32 bits"),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }
        }
        Failure::Error(error) => {
            let (kind, words) = match error {
                Error::Rows(words) => (Kind::ROWS, words),
                Error::Assertion(words) => (Kind::ASSERTION, words),
                Error::Overflow(words) => (Kind::OVERFLOW, words),
                Error::Devices(error) => match error {
                    devices::Error::Tech(tech::Error::Rules(words)) => (Kind::VALUE, words),
                    devices::Error::Tech(error @ tech::Error::NoGrid) => {
                        (Kind::ZERO_DIVISION, error.to_string())
                    }
                    devices::Error::Tech(error @ tech::Error::Overflow) => {
                        (Kind::OVERFLOW, error.to_string())
                    }
                    devices::Error::Tech(error @ tech::Error::NoStep) => {
                        (Kind::INDEX, error.to_string())
                    }
                    devices::Error::Key(key) => (Kind::KEY, key),
                    devices::Error::KeyInt(key) => (Kind::KEY, key.to_string()),
                    devices::Error::Index(words) => (Kind::INDEX, words),
                    error => (Kind::VALUE, error.to_string()),
                },
            };
            failed(kind, words)
        }
        Failure::Declaration(words) => failed(Kind::DECLARATION, words),
        Failure::Raised(kind, words) => failed(
            match kind {
                "StopIteration" => Kind::STOP_ITERATION,
                _ => Kind::RUNTIME,
            },
            words,
        ),
    }
}

fn failed(kind: message::failure::Kind, words: String) -> message::Problems {
    message::Problems {
        failure: MessageField::some(message::Failure {
            kind: EnumValue::from(kind),
            words,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The rows of the frame that `problems` names, as `declarations` declare
/// them, which the problems' paths number among its rows of transistors
/// and taps: each row, the place of each of those among them, and what
/// a path, the line before the rows and a problem of them all name.
struct Listing {
    rows: Vec<Native>,
    /// The place among `rows` of each row of transistors or of taps.
    held: Vec<usize>,
    /// The frame's path, "frames[1]", or "" for `place_rows`'.
    whole: String,
    /// What precedes a path within the frame, "frames[1].", or "".
    within: String,
    /// What a problem of them all is named, `place_rows(...)` or
    /// `frame('core', ...)`.
    named: String,
}

impl Listing {
    fn of(frame: &str, index: i32, declarations: &message::Declarations) -> Listing {
        let idx = usize::try_from(index).unwrap_or(usize::MAX);
        let rows: Vec<Native> = declarations
            .frames
            .get(idx)
            .map(|f| f.rows.iter().map(native_of).collect())
            .unwrap_or_default();
        let held = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, Native::Cell(_)))
            .map(|(k, _)| k)
            .collect();
        let (whole, within, named) = if frame.is_empty() {
            (String::new(), String::new(), "place_rows(...)".to_string())
        } else {
            let whole = format!("frames[{index}]");
            let within = format!("{whole}.");
            let named = format!("frame({}, ...)", ledare_literals::quoted(frame));
            (whole, within, named)
        };
        Listing {
            rows,
            held,
            whole,
            within,
            named,
        }
    }

    /// The row of transistors or of taps that `path` is, by its number
    /// among them, if it is one: `rows[2]`, whole.
    fn held_row(&self, path: &str) -> Option<usize> {
        let (k, end) = leading_row(path)?;
        (end == path.len() && k < self.held.len()).then_some(k)
    }

    /// `problem` with its path numbered among all the frame's rows, passive
    /// rows included, within the frame.
    fn numbered(&self, problem: &message::Problem) -> message::Problem {
        let path = if problem.path.is_empty() {
            self.whole.clone()
        } else {
            match leading_row(&problem.path) {
                Some((k, end)) if k < self.held.len() => format!(
                    "{}rows[{}]{}",
                    self.within,
                    self.held[k],
                    &problem.path[end..]
                ),
                _ => format!("{}{}", self.within, problem.path),
            }
        };
        message::Problem {
            path,
            ..problem.clone()
        }
    }
}

/// The number of the row that `path` begins with, "rows[2]", and where that
/// ends; None where it begins with none, or with a number past a `usize`'s,
/// which no row has.
fn leading_row(path: &str) -> Option<(usize, usize)> {
    let rest = path.strip_prefix("rows[")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || rest.as_bytes().get(digits) != Some(&b']') {
        return None;
    }
    let k = rest[..digits].parse().ok()?;
    Some((k, "rows[".len() + digits + 1))
}

/// Whether `problems` carries structured row problems (for a single frame in
/// `problems.problems` or for multiple frames in `problems.frames`).
pub fn has_problems(problems: &message::Problems) -> bool {
    !problems.problems.is_empty() || !problems.frames.is_empty()
}

/// The per-frame groups of `problems`: `problems.frames` when multiple frames
/// failed, otherwise the single frame in fields 1..3.
fn problem_groups(problems: &message::Problems) -> Vec<(&[message::Problem], &str, i32)> {
    if !problems.frames.is_empty() {
        problems
            .frames
            .iter()
            .map(|f| (f.problems.as_slice(), f.frame.as_str(), f.index))
            .collect()
    } else {
        vec![(
            problems.problems.as_slice(),
            problems.frame.as_str(),
            problems.index,
        )]
    }
}

/// The rows' own problems, `problems`, numbered among all the rows of their
/// frame, passive rows included, within it ("frames[1].rows[2]", and
/// "frames[1]" for a problem of them all), so that a path finds its row in
/// the call as written; `declarations` the rows as placed
/// (`DeclarationError.problems`).
pub fn numbered(
    problems: &message::Problems,
    declarations: &message::Declarations,
) -> Vec<message::Problem> {
    let mut out = Vec::new();
    for (group, frame, index) in problem_groups(problems) {
        let listing = Listing::of(frame, index, declarations);
        out.extend(group.iter().map(|p| listing.numbered(p)));
    }
    out
}

/// The rows' own problems, `problems`, in words, as `DeclarationError`
/// says them (decisions/rows.md, "Native placement's problems are plain
/// data, ..."): each on a line, a problem of a row after its source and
/// its declaration, "{source}: {row}: {wrong}; {valid}", without the
/// source where the row has none and without "; {valid}" where `valid` is
/// empty, a problem of them all after `place_rows(...)` or the frame's
/// `frame('core', ...)`, any other path as numbered ([`numbered`]); then an
/// empty line, a line "Rows:" or "Rows of frame('core', ...):", and each of
/// the frame's rows as the code that makes it, with its path, passive rows
/// included (repeated per affected frame when multiple frames fail).
/// `declarations` are the rows as placed, of which `problems` names the
/// affected frame(s).
pub fn rendered(problems: &message::Problems, declarations: &message::Declarations) -> String {
    let groups = problem_groups(problems);
    let listings: Vec<(&[message::Problem], &str, Listing)> = groups
        .into_iter()
        .map(|(group, frame, index)| (group, frame, Listing::of(frame, index, declarations)))
        .collect();
    let mut lines: Vec<String> = Vec::new();
    for (group, _, listing) in &listings {
        for problem in *group {
            let text = if problem.valid.is_empty() {
                problem.wrong.clone()
            } else {
                format!("{}; {}", problem.wrong, problem.valid)
            };
            if problem.path.is_empty() {
                lines.push(format!("{}: {text}", listing.named));
            } else if let Some(k) = listing.held_row(&problem.path) {
                let row = &listing.rows[listing.held[k]];
                lines.push(declarations::located(
                    &row.source().map(str::to_string),
                    &format!("{}: {text}", row.code()),
                ));
            } else {
                lines.push(format!("{}: {text}", listing.numbered(problem).path));
            }
        }
    }
    for (_, frame, listing) in &listings {
        lines.push(String::new());
        lines.push(if frame.is_empty() {
            "Rows:".to_string()
        } else {
            format!("Rows of {}:", listing.named)
        });
        for (k, row) in listing.rows.iter().enumerate() {
            lines.push(format!(
                "    {},  # {}rows[{k}]",
                row.code(),
                listing.within
            ));
        }
    }
    lines.join("\n")
}

/// The index of the row that `path` is, "rows[2]", if it is one.
fn row_index(path: &str) -> Option<usize> {
    let digits = path.strip_prefix("rows[")?.strip_suffix(']')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod tests;

/// A row's turns from their messages, each name and its turn, in order.
fn turns_of(turns: &[message::Turn]) -> Vec<(String, i64)> {
    turns
        .iter()
        .map(|t| (t.instance.clone(), t.degrees))
        .collect()
}

/// A row's turns as their messages, in order.
fn turns_message(turns: &[(String, i64)]) -> Vec<message::Turn> {
    turns
        .iter()
        .map(|(instance, degrees)| message::Turn {
            instance: instance.clone(),
            degrees: *degrees,
            ..Default::default()
        })
        .collect()
}
