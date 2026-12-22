// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `finish`'s records (proposals/done/layout_in_rust.md, step 6d-3), each of
//! `_Finishing`'s steps once every check has passed, in `finish_order`'s
//! order: what the cell records of the layout, in its `Geometry`, as
//! cell.py's `_records` writes the Python's records; the subcells that it
//! places flattened into it (subcells.py's `flatten`, its moves the crate
//! `flatten`'s); its n-wells' nets; and the cell finished.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    AllowUnrelatedConductors, DeviceRect, EndPadOutcome, G13Line, G13Outcome, GapAlike, GapsAlike,
    Geometry, GuardRing, NamedCut, PartialSameMetal, Placement, RelaxationStatement, RowGroup,
    SameMetalGroup, Shape, SizedCut, SubcellScope, TapRow, TransistorRow, TurnedDevice,
};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Device, device, intent, port};
use draw_inputs::Failure;
use draw_rows::Object;
use draw_rows::provenance::RowShapeKind;
use geometry::{Rect, Transform};
use parameters_rust_proto::ledare::{NoMatchedEnclosures, SingleCuts};
use physical_interface_rust_proto::ledare::{FlattenedSubcell, PlacedInstanceBinding};
use placement_rust_proto::ledare::rows::PlannedGroup;
use rows::declarations::CellRow;
use rows::native::Native;
use statements::{Relaxation, Relaxed, Stated};

use crate::cells::within;
use crate::checks::{RowView, RowsView};
use crate::relaxed::rect_message;
use crate::techniques_checks::int_of;
use crate::{Finishing, Stop, fingers_of, instances, intents};

/// A rectangle as cell.proto holds it, an element of a list.
fn rect_of(r: &Rect) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

/// A value that a field of the cell's message can't hold, refused as
/// protobuf refuses it, a ValueError, which `stick_layout` reports as it
/// reports a refusal. The Python refuses it where it writes the cell, the
/// program where it records it; no drawing reaches either.
pub(crate) fn out_of_range(value: i128) -> Stop {
    Stop::RaisedAs("ValueError", format!("Value out of range: {value}"))
}

/// `value` in a field of 32 bits.
fn int32(value: i64) -> Result<i32, Stop> {
    i32::try_from(value).map_err(|_| out_of_range(i128::from(value)))
}

/// `value`, exact, in a field of 32 bits.
fn int32_wide(value: i128) -> Result<i32, Stop> {
    i32::try_from(value).map_err(|_| out_of_range(value))
}

/// `value`, exact, in a field of 64 bits.
fn int64(value: i128) -> Result<i64, Stop> {
    i64::try_from(value).map_err(|_| out_of_range(value))
}

/// A plan's groups as a cell records them (layout.py's `_transistor_rows`).
fn row_groups(planned: &[PlannedGroup]) -> Result<Vec<RowGroup>, Stop> {
    planned
        .iter()
        .map(|g| {
            Ok(RowGroup {
                device: g.device.clone(),
                fingers: int32(g.fingers)?,
                flipped: g.flipped,
                matched: g.matched,
                ..Default::default()
            })
        })
        .collect()
}

/// A statement of nets and layers as a cell records it, its vias where
/// `at` (`RelaxationStatement`).
fn relaxation(s: &Relaxation, at: bool) -> RelaxationStatement {
    RelaxationStatement {
        nets: s.nets.clone(),
        layers: s.layers.clone(),
        why: s.why.clone(),
        at: if at { s.at.clone() } else { Vec::new() },
        ..Default::default()
    }
}

/// A row's declaration, of transistors or taps, as the rows' crate reads
/// it; None of another row.
fn cell_row(row: &RowView) -> Option<CellRow> {
    match rows::messages::native_of(row.declaration.as_ref()?) {
        Native::Cell(cell) => Some(cell),
        _ => None,
    }
}

/// What makes two dummies one (subcells.py's `_key`): the MOSFET but its
/// fingers, as protobuf writes it.
pub(crate) fn dummy_key(device: &Device) -> Vec<u8> {
    let mut key = match &device.kind {
        Some(device::Kind::Mosfet(m)) => (**m).clone(),
        _ => circuit_rust_proto::ledare::Mosfet::default(),
    };
    key.fingers = 0;
    key.encode_to_vec()
}

/// What tells one end's outcome from another's (subcells.py's `_end`): its
/// cut's layer and rectangle, its metal and its direction.
type End = (String, Rect, String, String);

fn end_of(o: &EndPadOutcome) -> End {
    let cut = o.cut.as_option();
    (
        cut.map(|c| c.layer.clone()).unwrap_or_default(),
        cell_tree::rect(cut.and_then(|c| c.rect.as_option())),
        o.metal.clone(),
        o.along.clone(),
    )
}

/// A statement of matched enclosures by its value, as a set of the
/// Python's dataclasses holds it.
fn enclosure_of(s: &NoMatchedEnclosures) -> (Vec<String>, String) {
    (s.devices.clone(), s.why.clone().unwrap_or_default())
}

/// Why a cell has no box: a cell, the given or one placed in it, of
/// nothing drawn, by its name; or a cell placed past 64 bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Boxless {
    Empty(String),
    Overflow,
}

/// The box of the cell made at `at` of `tree`, as `Cell.bbox` gives it
/// (`PyCellBase::bounds`): its shapes', its pins' and the cells' that it
/// places, where they stand, each cell's box found once; refused of a cell
/// of none, whichever it is, as `CellError` refuses it. A walk of a stack,
/// as the extension's.
pub(crate) fn cell_box(tree: &Tree, at: usize) -> Result<Rect, Boxless> {
    struct Frame {
        at: usize,
        next: usize,
        rects: Vec<Rect>,
    }
    let begun = |at: usize| {
        let mut rects = tree.cells()[at].rects.clone();
        rects.extend(
            crate::cells::pins(tree, at)
                .iter()
                .map(|pin| cell_tree::rect(pin.rect.as_option())),
        );
        Frame { at, next: 0, rects }
    };
    let mut found: HashMap<usize, Rect> = HashMap::new();
    let mut stack = vec![begun(at)];
    while let Some(frame) = stack.last_mut() {
        if let Some(instance) = tree.cells()[frame.at].instances.get(frame.next) {
            match found.get(&instance.cell) {
                Some(inner) => {
                    let moved = instance
                        .transform
                        .checked_rect(inner)
                        .ok_or(Boxless::Overflow)?;
                    frame.rects.push(moved);
                    frame.next += 1;
                }
                None => {
                    let child = begun(instance.cell);
                    stack.push(child);
                }
            }
            continue;
        }
        let Some(ended) = stack.pop() else { break };
        let bounds = Rect::bounding(ended.rects)
            .ok_or_else(|| Boxless::Empty(tree.name(ended.at).to_string()))?;
        found.insert(ended.at, bounds);
    }
    found.get(&at).copied().ok_or(Boxless::Overflow)
}

/// A rectangle's message as Python's `Rect.of` reads it and `Rect.proto`
/// writes it again: present, of its four corners.
fn rect_again(
    rect: &MessageField<
        cell_rust_proto::ledare::Rect,
        buffa::Inline<cell_rust_proto::ledare::Rect>,
    >,
) -> MessageField<cell_rust_proto::ledare::Rect, buffa::Inline<cell_rust_proto::ledare::Rect>> {
    rect_message(&cell_tree::rect(rect.as_option()))
}

/// A shape of a record as cell.py writes it: its layer, net and rectangle,
/// and its scope where `scoped`, nothing else.
fn shape_again(shape: Option<&Shape>, scoped: bool) -> Shape {
    let shape = shape.cloned().unwrap_or_default();
    Shape {
        layer: shape.layer,
        net: shape.net,
        rect: rect_again(&shape.rect),
        scope: if scoped { shape.scope } else { String::new() },
        ..Default::default()
    }
}

fn relaxation_again(s: &RelaxationStatement) -> RelaxationStatement {
    RelaxationStatement {
        nets: s.nets.clone(),
        layers: s.layers.clone(),
        why: s.why.clone(),
        at: s.at.clone(),
        ..Default::default()
    }
}

fn single_cuts_again(s: &SingleCuts) -> SingleCuts {
    SingleCuts {
        nets: s.nets.clone(),
        why: Some(s.why.clone().unwrap_or_default()),
        at: s.at.clone(),
        ..Default::default()
    }
}

fn allowed_again(s: &AllowUnrelatedConductors) -> AllowUnrelatedConductors {
    AllowUnrelatedConductors {
        members: s.members.clone(),
        why: s.why.clone(),
        ..Default::default()
    }
}

fn gaps_again(s: &GapsAlike) -> GapsAlike {
    GapsAlike {
        gaps: s
            .gaps
            .iter()
            .map(|g| GapAlike {
                upper: g.upper.clone(),
                lower: g.lower.clone(),
                width: g.width,
                ..Default::default()
            })
            .collect(),
        why: s.why.clone(),
        ..Default::default()
    }
}

fn named_again(n: &cell_rust_proto::ledare::NamedCut) -> cell_rust_proto::ledare::NamedCut {
    cell_rust_proto::ledare::NamedCut {
        via: n.via.clone(),
        cut: MessageField::some(shape_again(n.cut.as_option(), false)),
        head: n.head,
        ..Default::default()
    }
}

fn sized_again(n: &cell_rust_proto::ledare::SizedCut) -> cell_rust_proto::ledare::SizedCut {
    cell_rust_proto::ledare::SizedCut {
        device: n.device.clone(),
        terminal: n.terminal.clone(),
        cut: MessageField::some(shape_again(n.cut.as_option(), false)),
        ..Default::default()
    }
}

fn group_again(g: &RowGroup) -> RowGroup {
    RowGroup {
        device: g.device.clone(),
        fingers: g.fingers,
        flipped: g.flipped,
        matched: g.matched,
        ..Default::default()
    }
}

fn transistor_row_again(r: &TransistorRow) -> TransistorRow {
    TransistorRow {
        active: rect_again(&r.active),
        groups: r.groups.iter().map(group_again).collect(),
        symmetric: r.symmetric,
        images: r.images.iter().map(group_again).collect(),
        up: r.up,
        dummies: r.dummies,
        butted: r.butted,
        marks: r.marks.clone(),
        uncontacted: r.uncontacted.clone(),
        ..Default::default()
    }
}

fn tap_row_again(r: &TapRow) -> TapRow {
    TapRow {
        tap: rect_again(&r.tap),
        contact_rows: r.contact_rows,
        rail_height_nm: r.rail_height_nm,
        ..Default::default()
    }
}

fn ring_again(r: &GuardRing) -> GuardRing {
    GuardRing {
        name: r.name.clone(),
        net: r.net.clone(),
        well: r.well,
        devices: r.devices.clone(),
        top: rect_again(&r.top),
        bottom: rect_again(&r.bottom),
        left: rect_again(&r.left),
        right: rect_again(&r.right),
        contact_rows: r.contact_rows,
        around: r.around.clone(),
        ..Default::default()
    }
}

/// A subcell's records as the Python holds them: read from its library
/// into cell.py's records (`_read_records`, `_scope_record`) and written
/// again (`_records`, `_scope_proto`), each message built fresh of the
/// fields that a record keeps, so that what it drops drops (an unknown
/// field, a G13 outcome's line's or an end pad's cut's scope and source, a
/// G13 line's source) and a statement's `why` of parameters.proto is
/// written, "" where it was left out. A scope's turn of none of the four
/// refused as Python's `Transform` refuses it.
pub(crate) fn as_python_writes(sub: &Geometry) -> Result<Geometry, geometry::Unturned> {
    let mut subcells = Vec::with_capacity(sub.subcells.len());
    for scope in &sub.subcells {
        Transform::checked(scope.x, scope.y, i64::from(scope.rotation), scope.mirror)?;
        subcells.push(SubcellScope {
            path: scope.path.clone(),
            x: scope.x,
            y: scope.y,
            rotation: scope.rotation,
            mirror: scope.mirror,
            r#box: rect_again(&scope.r#box),
            transistor_rows: scope
                .transistor_rows
                .iter()
                .map(transistor_row_again)
                .collect(),
            tap_rows: scope.tap_rows.iter().map(tap_row_again).collect(),
            guard_rings: scope.guard_rings.iter().map(ring_again).collect(),
            least_rows: scope.least_rows.iter().map(relaxation_again).collect(),
            gaps_alike: scope.gaps_alike.iter().map(gaps_again).collect(),
            single_cuts: scope.single_cuts.iter().map(single_cuts_again).collect(),
            no_end_pads: scope.no_end_pads.iter().map(relaxation_again).collect(),
            least_widths: scope.least_widths.iter().map(relaxation_again).collect(),
            named_cuts: scope.named_cuts.iter().map(named_again).collect(),
            allow_unrelated_conductors: scope
                .allow_unrelated_conductors
                .iter()
                .map(allowed_again)
                .collect(),
            instances: scope.instances.clone(),
            sized_cuts: scope.sized_cuts.iter().map(sized_again).collect(),
            ..Default::default()
        });
    }
    Ok(Geometry {
        turned: sub
            .turned
            .iter()
            .map(|r| TurnedDevice {
                device: r.device.clone(),
                rotation: r.rotation,
                mirror: r.mirror,
                plates: r
                    .plates
                    .iter()
                    .map(|p| rect_of(&cell_tree::rect(Some(p))))
                    .collect(),
                ..Default::default()
            })
            .collect(),
        single_cuts: sub.single_cuts.iter().map(single_cuts_again).collect(),
        no_matched_enclosures: sub
            .no_matched_enclosures
            .iter()
            .map(|s| NoMatchedEnclosures {
                devices: s.devices.clone(),
                why: Some(s.why.clone().unwrap_or_default()),
                ..Default::default()
            })
            .collect(),
        allow_unrelated_conductors: sub
            .allow_unrelated_conductors
            .iter()
            .map(allowed_again)
            .collect(),
        partial_same_metal: sub
            .partial_same_metal
            .iter()
            .map(|s| PartialSameMetal {
                members: s.members.clone(),
                scope: s.scope.clone(),
                eligible: s
                    .eligible
                    .iter()
                    .map(|g| SameMetalGroup {
                        members: g.members.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        gaps_alike: sub.gaps_alike.iter().map(gaps_again).collect(),
        least_widths: sub.least_widths.iter().map(relaxation_again).collect(),
        no_end_pads: sub.no_end_pads.iter().map(relaxation_again).collect(),
        least_rows: sub.least_rows.iter().map(relaxation_again).collect(),
        g13_lines: sub
            .g13_lines
            .iter()
            .map(|f| G13Line {
                line: MessageField::some(shape_again(f.line.as_option(), true)),
                target_width_nm: f.target_width_nm,
                drawn_width_nm: f.drawn_width_nm,
                explanation: f.explanation,
                why: f.why.clone(),
                kind: f.kind,
                ..Default::default()
            })
            .collect(),
        guard_rings: sub.guard_rings.iter().map(ring_again).collect(),
        tap_rows: sub.tap_rows.iter().map(tap_row_again).collect(),
        transistor_rows: sub
            .transistor_rows
            .iter()
            .map(transistor_row_again)
            .collect(),
        g13_outcomes: sub
            .g13_outcomes
            .iter()
            .map(|o| G13Outcome {
                line: MessageField::some(shape_again(o.line.as_option(), false)),
                reason: o.reason.clone(),
                ..Default::default()
            })
            .collect(),
        end_pad_outcomes: sub
            .end_pad_outcomes
            .iter()
            .map(|o| EndPadOutcome {
                cut: MessageField::some(shape_again(o.cut.as_option(), false)),
                metal: o.metal.clone(),
                status: o.status,
                why: o.why.clone(),
                along: o.along.clone(),
                scope: o.scope.clone(),
                ..Default::default()
            })
            .collect(),
        named_cuts: sub.named_cuts.iter().map(named_again).collect(),
        sized_cuts: sub.sized_cuts.iter().map(sized_again).collect(),
        passives: sub.passives.iter().map(unit_again).collect(),
        fingers: sub.fingers.iter().map(unit_again).collect(),
        subcells,
        ..Default::default()
    })
}

fn unit_again(u: &DeviceRect) -> DeviceRect {
    DeviceRect {
        device: u.device.clone(),
        rect: rect_again(&u.rect),
        ..Default::default()
    }
}

/// `units`, a subcell's strips and plates or its channels, where its
/// placement `t` stands them: each of its device, its rectangle where `t`
/// puts it; None past 64 bits.
pub(crate) fn units_moved(units: &[DeviceRect], t: &Transform) -> Option<Vec<DeviceRect>> {
    units
        .iter()
        .map(|u| {
            Some(DeviceRect {
                device: u.device.clone(),
                rect: rect_message(&t.checked_rect(&cell_tree::rect(u.rect.as_option()))?),
                ..Default::default()
            })
        })
        .collect()
}

/// `units`, the rows' records of the strips and plates that their passive
/// rows drew (placement.proto's `Placed.passives`) or of the channels that
/// their transistor rows drew (`Placed.finger_units`), each with its device,
/// as the rows finally stand, in the order drawn, as the cell records them.
fn units_of(units: &[DeviceRect]) -> Vec<DeviceRect> {
    units
        .iter()
        .map(|u| DeviceRect {
            device: u.device.clone(),
            rect: rect_message(&cell_tree::rect(u.rect.as_option())),
            ..Default::default()
        })
        .collect()
}

/// The rows' instances that a flatten moves, each by its name: placed by
/// the cell's placements `old` before it, its new place among them once
/// those of `removed` are taken out; of one taken out, its placement as it
/// stood (`Object::Flattened`), as the Python's `_row_instances` keeps the
/// instance that the cell no longer places.
pub(crate) fn instances_moved(
    instances: &[(String, Object)],
    old: &[Placement],
    removed: &HashSet<usize>,
) -> Vec<(String, Object)> {
    let mut now: Vec<Option<usize>> = Vec::with_capacity(old.len());
    let mut kept = 0;
    for k in 0..old.len() {
        if removed.contains(&k) {
            now.push(None);
        } else {
            now.push(Some(kept));
            kept += 1;
        }
    }
    instances
        .iter()
        .filter_map(|(name, object)| match object {
            Object::Instance(at) => match (now.get(*at), old.get(*at)) {
                (Some(Some(k)), _) => Some((name.clone(), Object::Instance(*k))),
                (Some(None), Some(p)) => {
                    Some((name.clone(), Object::Flattened(Box::new(p.clone()))))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Why a subcell's record can't stand where its placement puts it: a turn
/// of none of the four, as Python's `Transform` refuses it, or a corner
/// past 64 bits.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unmoved {
    Unturned(geometry::Unturned),
    Overflow,
}

/// A subcell's records of its passives' turns where its placement `t`
/// stands them (`_turned`): each one's turn followed by `t`'s, its plates
/// where `t` puts them, sorted; kept in a placer that is a subcell itself,
/// `subcell`, whose own placer composes them again, and else where turned
/// a quarter; the list made whole before it is added.
pub(crate) fn turned_moved(
    records: &[TurnedDevice],
    t: &Transform,
    subcell: bool,
) -> Result<Vec<TurnedDevice>, Unmoved> {
    let mut turned = Vec::with_capacity(records.len());
    for record in records {
        let turn = Transform::checked(0, 0, i64::from(record.rotation), record.mirror)
            .map_err(Unmoved::Unturned)?
            .checked_then(&Transform {
                x: 0,
                y: 0,
                rotation: t.rotation,
                mirror: t.mirror,
            })
            .ok_or(Unmoved::Overflow)?;
        let mut plates = Vec::with_capacity(record.plates.len());
        for plate in &record.plates {
            plates.push(
                t.checked_rect(&cell_tree::rect(Some(plate)))
                    .ok_or(Unmoved::Overflow)?,
            );
        }
        plates.sort();
        if subcell || turn.rotation % 180 != 0 {
            turned.push(TurnedDevice {
                device: record.device.clone(),
                rotation: turn.rotation,
                mirror: turn.mirror,
                plates: plates.iter().map(rect_of).collect(),
                ..Default::default()
            });
        }
    }
    Ok(turned)
}

/// `records`, a cell's records of its passives' turns, with each of
/// `added` united with the record of its device, turn and mirror, its
/// plates added, sorted, each once; or added after them where none is
/// (`_united`).
pub(crate) fn united(records: &mut Vec<TurnedDevice>, added: Vec<TurnedDevice>) {
    for record in added {
        let same = records.iter_mut().find(|held| {
            held.device == record.device
                && held.rotation == record.rotation
                && held.mirror == record.mirror
        });
        match same {
            Some(held) => {
                let key = |r: &cell_rust_proto::ledare::Rect| (r.x0, r.y0, r.x1, r.y1);
                held.plates.extend(record.plates);
                held.plates.sort_by_key(key);
                held.plates.dedup_by_key(|r| key(r));
            }
            None => records.push(record),
        }
    }
}

/// A subcell's outcome of an end pad where its placement `t` stands it, of
/// its path `path` in the placer (`_end_pad_outcome`): its direction as the
/// placer reads it, turned with a quarter turn, its cut where `t` puts it,
/// and its scope the placer's name of it; None past 64 bits.
pub(crate) fn end_pad_moved(
    outcome: &EndPadOutcome,
    t: &Transform,
    path: &str,
) -> Option<EndPadOutcome> {
    let mut held = outcome.clone();
    if !outcome.along.is_empty() && t.rotation % 180 != 0 {
        held.along = if outcome.along == "y" { "x" } else { "y" }.to_string();
    }
    let cut = outcome.cut.as_option().cloned().unwrap_or_default();
    let rect = t.checked_rect(&cell_tree::rect(cut.rect.as_option()))?;
    held.cut = MessageField::some(Shape {
        rect: rect_message(&rect),
        ..cut
    });
    held.scope = within(path, &outcome.scope);
    Some(held)
}

/// The names of the blocks that a subcell places, as its scope holds
/// them: sorted, as Python sorts strs.
pub(crate) fn sorted_names<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut found: Vec<String> = names.map(str::to_string).collect();
    found.sort();
    found
}

/// Each n-well of `shapes` on the net that `nets` names of its rectangle,
/// as `connectivity` found its taps tying it, a flattened subcell's among
/// them; one that none ties on none, whatever net its drawing gave it
/// (`well_nets`).
pub(crate) fn wells_named(shapes: &mut [Shape], nets: &[(Rect, String)]) {
    let nets: HashMap<&Rect, &String> = nets.iter().map(|(r, net)| (r, net)).collect();
    for shape in shapes {
        if shape.layer == connectivity::NWELL {
            let rect = cell_tree::rect(shape.rect.as_option());
            shape.net = nets
                .get(&rect)
                .map(|net| (*net).clone())
                .unwrap_or_default();
        }
    }
}

/// A subcell's statements of the same metal over part of a matched
/// group, each of its drawing's path composed with the subcell's, `path`.
pub(crate) fn partials_moved(statements: &[PartialSameMetal], path: &str) -> Vec<PartialSameMetal> {
    statements
        .iter()
        .map(|s| PartialSameMetal {
            scope: within(path, &s.scope),
            ..s.clone()
        })
        .collect()
}

/// The names of `count` dummies, `dummy1`, `dummy2`, ..., in turn, by the
/// numbers that `taken`, the module's devices' and instances' names, don't
/// have (`_named_dummies`).
pub(crate) fn dummy_names(taken: &HashSet<&str>, count: usize) -> Vec<String> {
    let mut number: u64 = 0;
    let mut found = Vec::with_capacity(count);
    while found.len() < count {
        number += 1;
        let name = format!("dummy{number}");
        if !taken.contains(name.as_str()) {
            found.push(name);
        }
    }
    found
}

/// The scopes of the subcells that a subcell flattened in turn, where its
/// placement `t` stands them: each one's path within the subcell's,
/// `path`, and its transform followed by `t`'s (`scope.transform.then(t)`);
/// None past 64 bits.
pub(crate) fn scopes_moved(
    scopes: &[SubcellScope],
    t: &Transform,
    path: &str,
) -> Option<Vec<SubcellScope>> {
    let mut found = Vec::with_capacity(scopes.len());
    for scope in scopes {
        let composed = Transform {
            x: scope.x,
            y: scope.y,
            rotation: scope.rotation,
            mirror: scope.mirror,
        }
        .checked_then(t)?;
        found.push(SubcellScope {
            path: within(path, &scope.path),
            x: composed.x,
            y: composed.y,
            rotation: composed.rotation,
            mirror: composed.mirror,
            ..scope.clone()
        });
    }
    Some(found)
}

/// Builds a deterministic, stack-specific non-empty `via_name` shared by all
/// native cuts and enclosing native via pads belonging to one connected stack.
fn native_via_stack_name(
    scope: &str,
    owner: &str,
    net: &str,
    cut_layers: &str,
    stack_ordinal: usize,
) -> String {
    let origin = if !scope.is_empty() {
        scope
    } else if !owner.is_empty() {
        owner
    } else {
        "row"
    };
    if !net.is_empty() {
        format!("native:{origin}:{net}:{cut_layers}#{stack_ordinal}")
    } else {
        format!("native:{origin}:{cut_layers}#{stack_ordinal}")
    }
}

/// Checks whether a native non-terminal conductor shape acts as a tight
/// via-enclosure pad over unrecorded native cuts of the same `(net, scope)`
/// (such as MIM capacitor `m5`/`m4` top/bottom contact pads, resistor/diode
/// `up_to_m1` pads, or transistor contact landing pads) rather than a rail,
/// guard ring, bridging strap, or general wire.
///
/// Returns the indices into `native_cuts` covered by this pad when it qualifies
/// as a native via pad, or `None` when it should remain a wire.
#[allow(clippy::too_many_arguments)]
fn classify_native_via_pad(
    tech: &tech::Tech,
    shape_idx: usize,
    layer: &str,
    net: &str,
    rect: &Rect,
    scope: &str,
    excluded_rail_rects: &HashSet<(String, String, Rect)>,
    tap_spans: &HashSet<(String, String, i64, i64)>,
    native_cuts: &[(usize, &str, &str, Rect, &str)],
    native_conductors: &[(usize, &str, &str, Rect, &str)],
) -> Option<Vec<usize>> {
    if !tech.conductors().contains(&layer) {
        return None;
    }
    if excluded_rail_rects.contains(&(layer.to_string(), net.to_string(), *rect)) {
        return None;
    }
    if tap_spans.contains(&(net.to_string(), scope.to_string(), rect.x0, rect.x1))
        || tap_spans.contains(&(net.to_string(), scope.to_string(), rect.y0, rect.y1))
    {
        return None;
    }

    let mut covered_cut_positions: Vec<usize> = Vec::new();
    let mut covered_cut_rects: Vec<Rect> = Vec::new();
    let mut covered_cut_layers: BTreeSet<&str> = BTreeSet::new();
    for (pos, &(_, cut_layer, cut_net, cut_rect, cut_scope)) in native_cuts.iter().enumerate() {
        if cut_net != net || cut_scope != scope || !rect.contains(&cut_rect) {
            continue;
        }
        if tech
            .connects(cut_layer)
            .is_ok_and(|connected| connected.contains(&layer))
        {
            covered_cut_positions.push(pos);
            covered_cut_rects.push(cut_rect);
            covered_cut_layers.insert(cut_layer);
        }
    }
    if covered_cut_rects.is_empty() {
        return None;
    }

    // If a strictly smaller native conductor on the same (layer, net, scope)
    // already encloses some of these cuts (for example, parallel resistor unit
    // pads bridged by a spanning `m1` bar), this outer shape is a bridging
    // strap/wire rather than a via pad.
    let bridges_smaller_pads = native_conductors.iter().any(
        |&(other_idx, other_layer, other_net, other_rect, other_scope)| {
            other_idx != shape_idx
                && other_layer == layer
                && other_net == net
                && other_scope == scope
                && other_rect != *rect
                && rect.contains(&other_rect)
                && covered_cut_rects.iter().any(|c| other_rect.contains(c))
        },
    );
    if bridges_smaller_pads {
        return None;
    }

    let cuts_bbox = Rect::bounding(covered_cut_rects)?;
    let left = cuts_bbox.x0 - rect.x0;
    let right = rect.x1 - cuts_bbox.x1;
    let bottom = cuts_bbox.y0 - rect.y0;
    let top = rect.y1 - cuts_bbox.y1;

    let mut base_margin = 0i64;
    for &cut_layer in &covered_cut_layers {
        let enc = tech
            .enclosure(layer, cut_layer)
            .map_or(0, |e| e.sides.max(e.ends));
        let matched = tech.matched_enclosure(layer, cut_layer).unwrap_or(0);
        base_margin = base_margin.max(enc.max(matched));
    }

    let mut min_pad_width = tech.width(layer).unwrap_or(0);
    for cut_rule in &tech.pdk().layout.cuts {
        if cut_rule.below.iter().any(|below| below == layer) {
            let enc = tech
                .enclosure(layer, &cut_rule.name)
                .map_or(0, |e| e.sides.max(e.ends));
            let matched = tech.matched_enclosure(layer, &cut_rule.name).unwrap_or(0);
            min_pad_width = min_pad_width.max(cut_rule.size_nm + 2 * enc.max(matched));
        }
    }

    let grid = tech.grid().max(1);
    let min_area = tech.area(layer).unwrap_or(0);
    let axis_tight = |lo: i64, hi: i64, span: i64, other_span: i64| -> bool {
        if lo <= base_margin && hi <= base_margin {
            return true;
        }
        let symmetric = (lo - hi).abs() <= 2 * grid;
        if !symmetric {
            return false;
        }
        if span <= min_pad_width + 2 * grid {
            return true;
        }
        min_area > 0
            && i128::from((span - 2 * grid).max(0)) * i128::from(other_span) < i128::from(min_area)
    };
    if !axis_tight(left, right, rect.width(), rect.height())
        || !axis_tight(bottom, top, rect.height(), rect.width())
    {
        return None;
    }

    Some(covered_cut_positions)
}

/// Groups native cuts and their enclosing native via pads into connected stacks
/// so every cut and every pad in one stack shares a common, stack-specific
/// `via_name`, while separate stacks on the same row receive distinct names.
#[allow(clippy::too_many_arguments)]
fn build_native_via_stacks(
    tech: &tech::Tech,
    native_cuts: &[(usize, &str, &str, Rect, &str)],
    native_conductors: &[(usize, &str, &str, Rect, &str)],
    excluded_rail_rects: &HashSet<(String, String, Rect)>,
    tap_spans: &HashSet<(String, String, i64, i64)>,
    owner_for: &impl Fn(usize) -> ShapeOwner,
) -> HashMap<usize, (RowShapeKind, String)> {
    let mut native_pads: Vec<(usize, Vec<usize>)> = Vec::new();
    for &(shape_idx, layer, net, rect, scope) in native_conductors {
        if let Some(covered_cuts) = classify_native_via_pad(
            tech,
            shape_idx,
            layer,
            net,
            &rect,
            scope,
            excluded_rail_rects,
            tap_spans,
            native_cuts,
            native_conductors,
        ) {
            native_pads.push((shape_idx, covered_cuts));
        }
    }

    let num_cuts = native_cuts.len();
    let total = num_cuts + native_pads.len();
    let mut parent: Vec<usize> = (0..total).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    fn unite(parent: &mut [usize], a: usize, b: usize) {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            if ra < rb {
                parent[rb] = ra;
            } else {
                parent[ra] = rb;
            }
        }
    }

    for (pad_pos, (_, covered_cuts)) in native_pads.iter().enumerate() {
        let pad_node = num_cuts + pad_pos;
        for &cut_pos in covered_cuts {
            unite(&mut parent, pad_node, cut_pos);
        }
    }

    let mut components: BTreeMap<usize, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for cut_pos in 0..num_cuts {
        let root = find(&mut parent, cut_pos);
        components.entry(root).or_default().0.push(cut_pos);
    }
    for pad_pos in 0..native_pads.len() {
        let root = find(&mut parent, num_cuts + pad_pos);
        components.entry(root).or_default().1.push(pad_pos);
    }

    struct StackInfo<'a> {
        scope: &'a str,
        owner: String,
        net: &'a str,
        cut_layers: String,
        min_shape_idx: usize,
        cut_shapes: Vec<usize>,
        pad_shapes: Vec<usize>,
    }

    let mut stacks: Vec<StackInfo<'_>> = Vec::with_capacity(components.len());
    for (cut_positions, pad_positions) in components.into_values() {
        if cut_positions.is_empty() {
            continue;
        }
        let mut cut_layers_set: BTreeSet<&str> = BTreeSet::new();
        let mut cut_shapes: Vec<usize> = Vec::with_capacity(cut_positions.len());
        let mut min_shape_idx = usize::MAX;
        for &cut_pos in &cut_positions {
            let (shape_idx, layer, _, _, _) = native_cuts[cut_pos];
            cut_layers_set.insert(layer);
            cut_shapes.push(shape_idx);
            min_shape_idx = min_shape_idx.min(shape_idx);
        }
        let mut pad_shapes: Vec<usize> = Vec::with_capacity(pad_positions.len());
        for &pad_pos in &pad_positions {
            let shape_idx = native_pads[pad_pos].0;
            pad_shapes.push(shape_idx);
            min_shape_idx = min_shape_idx.min(shape_idx);
        }
        let (_, _, net, _, scope) = native_cuts[cut_positions[0]];
        let owner = owner_for(min_shape_idx).name;
        let cut_layers = cut_layers_set.into_iter().collect::<Vec<_>>().join("+");
        stacks.push(StackInfo {
            scope,
            owner,
            net,
            cut_layers,
            min_shape_idx,
            cut_shapes,
            pad_shapes,
        });
    }

    stacks.sort_by(|a, b| {
        (a.scope, a.owner.as_str(), a.net, a.min_shape_idx).cmp(&(
            b.scope,
            b.owner.as_str(),
            b.net,
            b.min_shape_idx,
        ))
    });

    let mut ordinals: HashMap<(&str, &str, &str), usize> = HashMap::new();
    let mut by_shape: HashMap<usize, (RowShapeKind, String)> = HashMap::new();
    for stack in &stacks {
        let ordinal_entry = ordinals
            .entry((stack.scope, stack.owner.as_str(), stack.net))
            .or_insert(0);
        let ordinal = *ordinal_entry;
        *ordinal_entry += 1;
        let name = native_via_stack_name(
            stack.scope,
            &stack.owner,
            stack.net,
            &stack.cut_layers,
            ordinal,
        );
        for &shape_idx in &stack.cut_shapes {
            by_shape.insert(shape_idx, (RowShapeKind::ViaCut, name.clone()));
        }
        for &shape_idx in &stack.pad_shapes {
            by_shape.insert(shape_idx, (RowShapeKind::ViaPad, name.clone()));
        }
    }
    by_shape
}

/// Whether two rectangles overlap in interior area or share a positive-length
/// edge (excluding corner-only contact).
fn shares_edge_or_overlaps(a: &Rect, b: &Rect) -> bool {
    if a.overlaps(b) {
        return true;
    }
    let touch_x = (a.x1 == b.x0 || b.x1 == a.x0) && a.y0 < b.y1 && b.y0 < a.y1;
    let touch_y = (a.y1 == b.y0 || b.y1 == a.y0) && a.x0 < b.x1 && b.x0 < a.x1;
    touch_x || touch_y
}

/// Matches `fingers::is_beside`: whether diffusion `r` reaches `channel`'s
/// `side` edge from outside along a positive-length stretch.
fn is_beside_channel(channel: &Rect, side: fingers::Side, r: &Rect) -> bool {
    match side {
        fingers::Side::Left => {
            r.y1.min(channel.y1) > r.y0.max(channel.y0) && r.x0 < channel.x0 && channel.x0 <= r.x1
        }
        fingers::Side::Right => {
            r.y1.min(channel.y1) > r.y0.max(channel.y0) && r.x0 <= channel.x1 && channel.x1 < r.x1
        }
        fingers::Side::Bottom => {
            r.x1.min(channel.x1) > r.x0.max(channel.x0) && r.y0 < channel.y0 && channel.y0 <= r.y1
        }
        fingers::Side::Top => {
            r.x1.min(channel.x1) > r.x0.max(channel.x0) && r.y0 <= channel.y1 && channel.y1 < r.y1
        }
    }
}

/// Determines which axis the poly gate crosses `channel` along (`Y` means
/// vertical gate with left/right diffusions; `X` means horizontal gate with
/// bottom/top diffusions), matching `fingers::finger`.
fn channel_gate_direction(
    channel: &Rect,
    polys: &[spacing::Shape<'_>],
    diff_regions: &[spacing::Shape<'_>],
) -> fingers::Direction {
    let over: Vec<Rect> = polys
        .iter()
        .filter(|p| p.rect.overlaps(channel))
        .map(|p| p.rect)
        .collect();
    if let Some(rect) = Rect::bounding(over) {
        let mut crossing = Vec::new();
        if rect.y0 < channel.y0
            && rect.y1 > channel.y1
            && rect.x0 <= channel.x0
            && rect.x1 >= channel.x1
        {
            crossing.push(fingers::Direction::Y);
        }
        if rect.x0 < channel.x0
            && rect.x1 > channel.x1
            && rect.y0 <= channel.y0
            && rect.y1 >= channel.y1
        {
            crossing.push(fingers::Direction::X);
        }
        if crossing.len() > 1 {
            let has_side = |side: fingers::Side| {
                diff_regions
                    .iter()
                    .any(|d| is_beside_channel(channel, side, &d.rect))
            };
            let ended: Vec<fingers::Direction> = crossing
                .iter()
                .copied()
                .filter(|&dir| {
                    let (first, second) = match dir {
                        fingers::Direction::Y => (fingers::Side::Left, fingers::Side::Right),
                        fingers::Direction::X => (fingers::Side::Bottom, fingers::Side::Top),
                    };
                    has_side(first) && has_side(second)
                })
                .collect();
            if !ended.is_empty() {
                crossing = ended;
            }
        }
        if let Some(&dir) = crossing.first() {
            return dir;
        }
    }
    let has_lr = diff_regions.iter().any(|d| {
        is_beside_channel(channel, fingers::Side::Left, &d.rect)
            || is_beside_channel(channel, fingers::Side::Right, &d.rect)
    });
    if has_lr {
        fingers::Direction::Y
    } else {
        fingers::Direction::X
    }
}

/// Resolved row ownership for a native shape: keeps explicit user-declared row
/// names (including a row literally named `"rows"`) distinct from the generic
/// native-rows fallback.
#[derive(Clone, Debug)]
struct ShapeOwner {
    name: String,
    is_fallback: bool,
}

/// Groups physical shapes `(shape_idx, owner, is_fallback, net, rect)` into
/// connected components under `shares_edge_or_overlaps` within each `net` and
/// assigns each component a stable logical endpoint ID (`"<prefix>:<owner>:<net>"`
/// or `"<prefix>:<owner>:<net>:<k>"` when multiple disconnected components share
/// the same canonical owner and net).
fn assign_connected_physical_endpoints(
    prefix: &str,
    items: &[(usize, String, bool, String, Rect)],
) -> HashMap<usize, String> {
    if items.is_empty() {
        return HashMap::new();
    }
    let n = items.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for i in 0..n {
        for j in (i + 1)..n {
            if items[i].3 == items[j].3 && shares_edge_or_overlaps(&items[i].4, &items[j].4) {
                let ra = find(&mut parent, i);
                let rb = find(&mut parent, j);
                if ra != rb {
                    parent[rb] = ra;
                }
            }
        }
    }
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        by_root.entry(find(&mut parent, i)).or_default().push(i);
    }
    // Group components by `(canonical_owner, net)` so disconnected components
    // sharing the same owner get deterministic sorted `:0`, `:1`, ... suffixes.
    type CompEntry = ((i64, i64, i64, i64), Vec<usize>);
    let mut grouped: BTreeMap<(String, String), Vec<CompEntry>> = BTreeMap::new();
    for members in by_root.into_values() {
        let net = items[members[0]].3.clone();
        let mut preferred_owner: Option<&str> = None;
        let mut fallback_owner: Option<&str> = None;
        let mut min_key = (i64::MAX, i64::MAX, i64::MAX, i64::MAX);
        for &m in &members {
            let (_, ref owner, is_fallback, _, r) = items[m];
            min_key = min_key.min((r.y0, r.x0, r.y1, r.x1));
            if !owner.is_empty() {
                if !is_fallback {
                    preferred_owner = match preferred_owner {
                        Some(cur) if cur <= owner.as_str() => Some(cur),
                        _ => Some(owner.as_str()),
                    };
                } else {
                    fallback_owner.get_or_insert(owner.as_str());
                }
            }
        }
        let canon_owner = preferred_owner
            .or(fallback_owner)
            .unwrap_or("unowned")
            .to_string();
        grouped
            .entry((canon_owner, net))
            .or_default()
            .push((min_key, members));
    }
    let mut result: HashMap<usize, String> = HashMap::with_capacity(n);
    for ((canon_owner, net), mut comps) in grouped {
        comps.sort_by_key(|(k, _)| *k);
        let multiple = comps.len() > 1;
        for (comp_idx, (_, members)) in comps.into_iter().enumerate() {
            let label = if multiple {
                format!("{prefix}:{canon_owner}:{net}:{comp_idx}")
            } else {
                format!("{prefix}:{canon_owner}:{net}")
            };
            for m in members {
                result.insert(items[m].0, label.clone());
            }
        }
    }
    result
}

/// Schematic & placed-row device metadata used to resolve logical endpoint
/// identities (`"<device>.<terminal>"`, `"tap:..."`, `"dummy:..."`) for each
/// `TerminalPiece` recorded in `record_native_shapes_provenance`.
struct TerminalEndpointContext<'a> {
    mosfets: Vec<(String, circuit_rust_proto::ledare::Mosfet)>,
    resistors: HashMap<String, &'a circuit_rust_proto::ledare::PdkResistor>,
    capacitors: HashMap<String, &'a circuit_rust_proto::ledare::PdkCapacitor>,
    diodes: HashMap<String, &'a circuit_rust_proto::ledare::PdkDiode>,
    passive_units: Vec<(String, Rect)>,
    /// Placed row contacts carrying explicit `(device, terminal)`:
    /// `(row_name, device, terminal, net, rect)`.
    placed_contacts: Vec<(String, String, String, String, Rect)>,
    /// Expanded left-to-right real MOSFET finger sequences per transistor row
    /// name, used as a tie-breaker when parallel identical MOSFETs cannot be
    /// distinguished by `fingers::channels` alone.
    transistor_rows: HashMap<String, Vec<String>>,
    /// Diode device names declared in each `Diodes` row.
    diode_rows: HashMap<String, Vec<String>>,
}

/// Records provenance for a slice of unrecorded native/row shapes belonging to
/// this cell before subcell flattening.
#[allow(clippy::too_many_arguments)]
fn record_native_shapes_provenance(
    provenance: &mut draw_rows::provenance::DrawingProvenance,
    tech: &tech::Tech,
    shapes: &[(usize, String, String, Rect, String)],
    recorded_contribs: &HashSet<u32>,
    recorded_owners: &HashSet<u32>,
    owner_for: impl Fn(usize) -> ShapeOwner,
    excluded_rail_rects: &HashSet<(String, String, Rect)>,
    endpoint_ctx: &TerminalEndpointContext<'_>,
) -> Result<(), Stop> {
    let spacing_shapes: Vec<spacing::Shape<'_>> = shapes
        .iter()
        .map(|(_, layer, net, rect, _)| spacing::Shape {
            layer: layer.as_str(),
            rect: *rect,
            net: net.as_str(),
        })
        .collect();
    let matcher = connectivity::DeviceTerminalMatcher::new(&spacing_shapes, tech);

    // Resolve MOSFET finger channels via `fingers::channels`, supplemented by
    // declared transistor-row patterns for parallel identical MOSFETs.
    let mosfets_by_name: HashMap<&str, &circuit_rust_proto::ledare::Mosfet> = endpoint_ctx
        .mosfets
        .iter()
        .map(|(n, m)| (n.as_str(), m))
        .collect();
    let mut channel_device_by_idx: HashMap<usize, String> =
        fingers::channels_at(&spacing_shapes, &endpoint_ctx.mosfets)
            .into_iter()
            .map(|(dev, at)| (at, dev))
            .collect();
    if !endpoint_ctx.transistor_rows.is_empty() {
        let mut channels_by_row: HashMap<String, Vec<(i64, usize)>> = HashMap::new();
        for (idx, layer, net, rect, _) in shapes {
            if layer == "diff" && net.is_empty() {
                let owner = owner_for(*idx);
                if !owner.is_fallback && endpoint_ctx.transistor_rows.contains_key(&owner.name) {
                    channels_by_row
                        .entry(owner.name)
                        .or_default()
                        .push((rect.x0, *idx));
                }
            }
        }
        for (row_name, mut chs) in channels_by_row {
            let Some(seq) = endpoint_ctx.transistor_rows.get(&row_name) else {
                continue;
            };
            chs.sort_by_key(|(x0, idx)| (*x0, *idx));
            if chs.len() < seq.len() || (chs.len() - seq.len()) % 2 != 0 {
                continue;
            }
            let side_dummies = (chs.len() - seq.len()) / 2;
            let interior = &chs[side_dummies..side_dummies + seq.len()];
            let consistent = interior.iter().zip(seq.iter()).all(|((_, idx), dev)| {
                channel_device_by_idx
                    .get(idx)
                    .is_none_or(|found| found == dev)
            });
            if consistent {
                for ((_, idx), dev) in interior.iter().zip(seq.iter()) {
                    channel_device_by_idx
                        .entry(*idx)
                        .or_insert_with(|| dev.clone());
                }
            }
        }
    }
    let mosfet_channels: Vec<(String, Rect)> = channel_device_by_idx
        .iter()
        .map(|(&idx, dev)| (dev.clone(), shapes[idx].3))
        .collect();
    let poly_shapes: Vec<spacing::Shape<'_>> = spacing_shapes
        .iter()
        .filter(|s| s.layer == "poly" && !s.net.is_empty())
        .copied()
        .collect();
    let diff_shapes: Vec<spacing::Shape<'_>> = spacing_shapes
        .iter()
        .filter(|s| s.layer == "diff" && !s.net.is_empty())
        .copied()
        .collect();

    // First pass over terminal pieces to classify and identify physical-only
    // groups (taps, dummy gates, dummy diffusions) so touching subdivisions of
    // one physical tap or guard ring receive one shared logical endpoint.
    let mut classified_terminals: Vec<(usize, connectivity::DeviceTerminalKind, String)> =
        Vec::new();
    let mut resolved_endpoints: HashMap<usize, Vec<String>> = HashMap::new();
    let mut non_diode_taps: Vec<(usize, String, bool, String, Rect)> = Vec::new();
    let mut dummy_gates: Vec<(usize, String, bool, String, Rect)> = Vec::new();
    let mut dummy_diffs: Vec<(usize, String, bool, String, Rect)> = Vec::new();

    for (idx, layer, net, rect, _) in shapes {
        if net.is_empty() || tech.is_cut(layer) || !tech.is_conductor(layer) {
            continue;
        }
        let Some(term_kind) = matcher.terminal_kind(layer, rect) else {
            continue;
        };
        let owner = owner_for(*idx);
        classified_terminals.push((*idx, term_kind, owner.name.clone()));
        let mut eps: Vec<String> = Vec::new();
        match term_kind {
            connectivity::DeviceTerminalKind::Gate => {
                for (dev, ch) in &mosfet_channels {
                    if ch.overlaps(rect)
                        && mosfets_by_name
                            .get(dev.as_str())
                            .is_some_and(|m| m.g == *net)
                    {
                        eps.push(format!("{dev}.g"));
                    }
                }
                if eps.is_empty() {
                    dummy_gates.push((*idx, owner.name, owner.is_fallback, net.clone(), *rect));
                }
            }
            connectivity::DeviceTerminalKind::Diff => {
                for (dev, ch) in &mosfet_channels {
                    if shares_edge_or_overlaps(ch, rect)
                        && let Some(m) = mosfets_by_name.get(dev.as_str())
                    {
                        if m.d == *net && m.s == *net {
                            // Tied drain and source: match `fingers::diffusions`
                            // convention (source on the first end: Left for
                            // vertical gates, Bottom for horizontal gates;
                            // drain on the second end: Right / Top).
                            let dir = channel_gate_direction(ch, &poly_shapes, &diff_shapes);
                            let (first, second) = match dir {
                                fingers::Direction::Y => {
                                    (fingers::Side::Left, fingers::Side::Right)
                                }
                                fingers::Direction::X => {
                                    (fingers::Side::Bottom, fingers::Side::Top)
                                }
                            };
                            if is_beside_channel(ch, first, rect) {
                                eps.push(format!("{dev}.s"));
                            }
                            if is_beside_channel(ch, second, rect) {
                                eps.push(format!("{dev}.d"));
                            }
                        } else {
                            if m.d == *net {
                                eps.push(format!("{dev}.d"));
                            }
                            if m.s == *net {
                                eps.push(format!("{dev}.s"));
                            }
                        }
                    }
                }
                if eps.is_empty() {
                    for (_, dev, term, c_net, c_rect) in &endpoint_ctx.placed_contacts {
                        if endpoint_ctx.diodes.contains_key(dev)
                            && c_net == net
                            && c_rect.overlaps(rect)
                        {
                            eps.push(format!("{dev}.{term}"));
                        }
                    }
                }
                if eps.is_empty()
                    && !owner.is_fallback
                    && let Some(row_diodes) = endpoint_ctx.diode_rows.get(&owner.name)
                {
                    for dev in row_diodes {
                        if let Some(d) = endpoint_ctx.diodes.get(dev) {
                            if d.a == *net {
                                eps.push(format!("{dev}.a"));
                            }
                            if d.c == *net {
                                eps.push(format!("{dev}.c"));
                            }
                        }
                    }
                }
                if eps.is_empty() && endpoint_ctx.diode_rows.is_empty() {
                    let matching: Vec<String> = endpoint_ctx
                        .diodes
                        .iter()
                        .flat_map(|(dev, d)| {
                            let mut out = Vec::new();
                            if d.a == *net {
                                out.push(format!("{dev}.a"));
                            }
                            if d.c == *net {
                                out.push(format!("{dev}.c"));
                            }
                            out
                        })
                        .collect();
                    if matching.len() == 1 {
                        eps.extend(matching);
                    }
                }
                if eps.is_empty() {
                    dummy_diffs.push((*idx, owner.name, owner.is_fallback, net.clone(), *rect));
                }
            }
            connectivity::DeviceTerminalKind::ResistorHead => {
                let mut contact_devices: HashSet<&str> = HashSet::new();
                for (_, dev, term, c_net, c_rect) in &endpoint_ctx.placed_contacts {
                    if endpoint_ctx.resistors.contains_key(dev)
                        && c_net == net
                        && c_rect.overlaps(rect)
                    {
                        contact_devices.insert(dev.as_str());
                        eps.push(format!("{dev}.{term}"));
                    }
                }
                for (dev, body_rect) in &endpoint_ctx.passive_units {
                    if let Some(r) = endpoint_ctx.resistors.get(dev)
                        && shares_edge_or_overlaps(body_rect, rect)
                    {
                        if r.a == *net && r.b != *net {
                            eps.push(format!("{dev}.a"));
                        } else if r.b == *net && r.a != *net {
                            eps.push(format!("{dev}.b"));
                        } else if r.a == *net && r.b == *net {
                            if !contact_devices.contains(dev.as_str()) {
                                eps.push(format!("{dev}.a"));
                                eps.push(format!("{dev}.b"));
                            }
                        } else {
                            eps.push(format!("{dev}:internal:{net}"));
                        }
                    }
                }
                if eps.is_empty() {
                    for (dev, r) in &endpoint_ctx.resistors {
                        if r.a == *net {
                            eps.push(format!("{dev}.a"));
                        }
                        if r.b == *net {
                            eps.push(format!("{dev}.b"));
                        }
                    }
                }
                if eps.is_empty() {
                    let lbl = if owner.name.is_empty() {
                        "unowned"
                    } else {
                        &owner.name
                    };
                    eps.push(format!("resistor_head:{lbl}:{net}"));
                }
            }
            connectivity::DeviceTerminalKind::CapacitorTopPlate
            | connectivity::DeviceTerminalKind::CapacitorBottomPlate => {
                let is_top = matches!(
                    term_kind,
                    connectivity::DeviceTerminalKind::CapacitorTopPlate
                );
                for (dev, plate_rect) in &endpoint_ctx.passive_units {
                    if let Some(c) = endpoint_ctx.capacitors.get(dev)
                        && plate_rect.overlaps(rect)
                    {
                        if is_top && c.a == *net {
                            eps.push(format!("{dev}.a"));
                        } else if !is_top && c.b == *net {
                            eps.push(format!("{dev}.b"));
                        } else if c.a == *net {
                            eps.push(format!("{dev}.a"));
                        } else if c.b == *net {
                            eps.push(format!("{dev}.b"));
                        }
                    }
                }
                if eps.is_empty() {
                    for (_, dev, term, c_net, c_rect) in &endpoint_ctx.placed_contacts {
                        if endpoint_ctx.capacitors.contains_key(dev)
                            && c_net == net
                            && c_rect.overlaps(rect)
                        {
                            eps.push(format!("{dev}.{term}"));
                        }
                    }
                }
                if eps.is_empty() {
                    for (dev, c) in &endpoint_ctx.capacitors {
                        if is_top && c.a == *net {
                            eps.push(format!("{dev}.a"));
                        } else if !is_top && c.b == *net {
                            eps.push(format!("{dev}.b"));
                        }
                    }
                }
                if eps.is_empty() {
                    let lbl = if owner.name.is_empty() {
                        "unowned"
                    } else {
                        &owner.name
                    };
                    eps.push(format!("{}:{lbl}:{net}", term_kind.as_str()));
                }
            }
            connectivity::DeviceTerminalKind::Tap => {
                if !owner.is_fallback
                    && let Some(row_diodes) = endpoint_ctx.diode_rows.get(&owner.name)
                {
                    for dev in row_diodes {
                        if let Some(d) = endpoint_ctx.diodes.get(dev) {
                            let inner_term = endpoint_ctx
                                .placed_contacts
                                .iter()
                                .find(|(r, cd, _, _, _)| r == &owner.name && cd == dev)
                                .map(|(_, _, t, _, _)| t.as_str());
                            match inner_term {
                                Some("a") if d.c == *net => eps.push(format!("{dev}.c")),
                                Some("c") if d.a == *net => eps.push(format!("{dev}.a")),
                                _ => {
                                    if d.a == *net {
                                        eps.push(format!("{dev}.a"));
                                    }
                                    if d.c == *net {
                                        eps.push(format!("{dev}.c"));
                                    }
                                }
                            }
                        }
                    }
                }
                if eps.is_empty() {
                    non_diode_taps.push((*idx, owner.name, owner.is_fallback, net.clone(), *rect));
                }
            }
        }
        if !eps.is_empty() {
            eps.sort();
            eps.dedup();
            resolved_endpoints.insert(*idx, eps);
        }
    }
    for (idx, ep) in assign_connected_physical_endpoints("tap", &non_diode_taps) {
        resolved_endpoints.insert(idx, vec![ep]);
    }
    for (idx, ep) in assign_connected_physical_endpoints("dummy:gate", &dummy_gates) {
        resolved_endpoints.insert(idx, vec![ep]);
    }
    for (idx, ep) in assign_connected_physical_endpoints("dummy:diff", &dummy_diffs) {
        resolved_endpoints.insert(idx, vec![ep]);
    }
    let _ = classified_terminals;

    let mut tap_spans: HashSet<(String, String, i64, i64)> = HashSet::new();
    let mut native_cuts: Vec<(usize, &str, &str, Rect, &str)> = Vec::new();
    let mut native_conductors: Vec<(usize, &str, &str, Rect, &str)> = Vec::new();
    for (idx, layer, net, rect, scope) in shapes {
        if net.is_empty() {
            continue;
        }
        if layer == "tap" {
            tap_spans.insert((net.clone(), scope.clone(), rect.x0, rect.x1));
            tap_spans.insert((net.clone(), scope.clone(), rect.y0, rect.y1));
        }
        let Ok(shape_index) = u32::try_from(*idx) else {
            continue;
        };
        if recorded_contribs.contains(&shape_index) {
            continue;
        }
        if tech.is_cut(layer) {
            native_cuts.push((*idx, layer.as_str(), net.as_str(), *rect, scope.as_str()));
        } else if tech.is_conductor(layer) && matcher.terminal_kind(layer, rect).is_none() {
            native_conductors.push((*idx, layer.as_str(), net.as_str(), *rect, scope.as_str()));
        }
    }

    let native_vias = build_native_via_stacks(
        tech,
        &native_cuts,
        &native_conductors,
        excluded_rail_rects,
        &tap_spans,
        &owner_for,
    );

    for (idx, layer, net, rect, scope) in shapes {
        if net.is_empty() {
            continue;
        }
        let is_cut = tech.is_cut(layer);
        let is_conductor = !is_cut && tech.is_conductor(layer);
        if !is_cut && !is_conductor {
            continue;
        }
        let shape_index = u32::try_from(*idx)
            .map_err(|_| Stop::Failed(Failure::Unread("shapes past u32".to_string())))?;
        let owner = owner_for(*idx);
        let need_contrib = !recorded_contribs.contains(&shape_index);
        let need_owner = !recorded_owners.contains(&shape_index);

        if is_conductor && let Some(term_kind) = matcher.terminal_kind(layer, rect) {
            let endpoints = resolved_endpoints
                .remove(idx)
                .unwrap_or_else(|| vec![format!("{}:{}:{net}", term_kind.as_str(), owner.name)]);
            provenance.record_terminal_piece(
                shape_index,
                scope,
                &owner.name,
                owner.is_fallback,
                term_kind.as_str(),
                layer,
                net,
                rect,
                endpoints,
                need_contrib,
            );
            if need_owner {
                provenance.record_row_shape(
                    shape_index,
                    scope,
                    &owner.name,
                    layer,
                    net,
                    rect,
                    RowShapeKind::Wire,
                    "",
                    false,
                    true,
                );
            }
        } else if need_contrib || need_owner {
            let (row_kind, via_name) = if let Some((kind, name)) = native_vias.get(idx) {
                (*kind, name.clone())
            } else if is_cut {
                (
                    RowShapeKind::ViaCut,
                    native_via_stack_name(scope, &owner.name, net, layer, 0),
                )
            } else {
                (RowShapeKind::Wire, String::new())
            };
            provenance.record_row_shape(
                shape_index,
                scope,
                &owner.name,
                layer,
                net,
                rect,
                row_kind,
                &via_name,
                need_contrib,
                need_owner,
            );
        }
    }
    Ok(())
}

/// What the flatten keeps from one subcell to the next (subcells.py's
/// `flatten` and `_Records`): the names of the cell's instances, the plan
/// of its dummies, the ends whose outcomes it holds, its statements of
/// matched enclosures, and the blocks that its subcells place, placed
/// again, in turn.
struct Flattening<'t> {
    names: flatten::Names<Vec<u8>>,
    dummies: flatten::Dummies<Vec<u8>>,
    ends: HashSet<End>,
    enclosures: HashSet<(Vec<String>, String)>,
    placed: Vec<Placement>,
    /// The cell that each of `placed` places: its subcell's tree and its
    /// place there.
    cells: Vec<(&'t Tree, usize)>,
}

impl<'t> Finishing<'_, 't> {
    /// The record `step`, `_Finishing`'s method of its name.
    pub(crate) fn record(&mut self, step: &str) -> Result<(), Stop> {
        match step {
            "named_dummies" => self.named_dummies(),
            "turned" => {
                let found = self.turned_devices()?;
                self.drawing.cell.turned = found;
                // Each strip and plate, and each channel, that the rows drew,
                // with its device, which the flatten adds its subcells' to.
                let view = RowsView::of(self)?;
                let placed = view.as_ref().map(|v| &v.placed);
                self.drawing.cell.passives =
                    placed.map_or_else(Vec::new, |p| units_of(&p.passives));
                self.drawing.cell.fingers =
                    placed.map_or_else(Vec::new, |p| units_of(&p.finger_units));
                Ok(())
            }
            // A subcell's own drawing's top plates of the block's
            // capacitors, which its placer credits it with; none in a
            // block's cell, which nothing places as a subcell.
            "units" => {
                if self.part().is_some() {
                    self.drawing.cell.units = self.drawn_units.clone();
                }
                // The tally of what the drawing drew of each capacitor that
                // `fingers` counted by its plates, its own and its
                // subcells' records, rather than its rows' patterns.
                for (device, count) in self.plated.clone() {
                    self.drawing.own.drawn.insert(device, count);
                }
                Ok(())
            }
            "single_cuts" => {
                let found: Vec<SingleCuts> = self
                    .stated()
                    .filter_map(|s| match s {
                        Stated::SingleCuts(c) => Some(SingleCuts {
                            nets: c.nets.clone(),
                            why: Some(c.why.clone()),
                            at: c.at.clone(),
                            ..Default::default()
                        }),
                        _ => None,
                    })
                    .collect();
                self.drawing.cell.single_cuts = found;
                Ok(())
            }
            "guard_rings" => {
                let found = self.guard_rings()?;
                self.drawing.cell.guard_rings = found;
                Ok(())
            }
            "tap_rows" => {
                let found = self.tap_rows()?;
                self.drawing.cell.tap_rows = found;
                Ok(())
            }
            "transistor_rows" => {
                let found = self.transistor_rows()?;
                self.drawing.cell.transistor_rows = found;
                Ok(())
            }
            "least_widths" => {
                let found = self.relaxation_records(Relaxed::LeastWidths, false);
                self.drawing.cell.least_widths = found;
                Ok(())
            }
            "no_matched_enclosures" => {
                let found: Vec<NoMatchedEnclosures> = self
                    .stated()
                    .filter_map(|s| match s {
                        Stated::NoMatchedEnclosures(n) => Some(NoMatchedEnclosures {
                            devices: n.devices.clone(),
                            why: Some(n.why.clone()),
                            ..Default::default()
                        }),
                        _ => None,
                    })
                    .collect();
                self.drawing.cell.no_matched_enclosures = found;
                Ok(())
            }
            "allow_unrelated_conductors" => {
                let found: Vec<AllowUnrelatedConductors> = self
                    .stated()
                    .filter_map(|s| match s {
                        Stated::AllowUnrelatedConductors(a) => Some(AllowUnrelatedConductors {
                            members: a.members.clone(),
                            why: a.why.clone(),
                            ..Default::default()
                        }),
                        _ => None,
                    })
                    .collect();
                self.drawing.cell.allow_unrelated_conductors = found;
                Ok(())
            }
            "partial_same_metal" => {
                let found = self.partial_same_metal()?;
                self.drawing.cell.partial_same_metal = found;
                Ok(())
            }
            "gaps_alike" => {
                let found = self.gaps_alike()?;
                self.drawing.cell.gaps_alike = found;
                Ok(())
            }
            "no_end_pads" => {
                let found = self.relaxation_records(Relaxed::NoEndPads, true);
                self.drawing.cell.no_end_pads = found;
                Ok(())
            }
            "least_rows" => {
                let found: Vec<RelaxationStatement> = self
                    .stated()
                    .filter_map(|s| match s {
                        Stated::Relaxation(r)
                            if r.kind == Relaxed::LeastSpaces
                                && r.layers.iter().any(|l| l == "poly" || l == "diff") =>
                        {
                            Some(relaxation(r, false))
                        }
                        _ => None,
                    })
                    .collect();
                self.drawing.cell.least_rows = found;
                Ok(())
            }
            "named_cuts" => {
                // The cuts that the cell records by what drew them: the
                // routing's vias' and the rows' that their sizes set.
                let found = self.named_cuts()?;
                self.drawing.cell.named_cuts = found;
                let sized = self.sized_cuts()?;
                self.drawing.cell.sized_cuts = sized;
                // How the block states its single cuts, which the redundant
                // cuts' failure asks a statement of.
                self.drawing.cell.procedural = self.inputs.source.script();
                Ok(())
            }
            "abutting" => {
                // In `_SIDES`' order, as `_records` writes them.
                let named: HashSet<&str> =
                    self.drawing.own.abutting.iter().map(|e| e.name()).collect();
                let found: Vec<EnumValue<port::Edge>> = [
                    ("top", port::Edge::TOP),
                    ("bottom", port::Edge::BOTTOM),
                    ("left", port::Edge::LEFT),
                    ("right", port::Edge::RIGHT),
                ]
                .into_iter()
                .filter(|(side, _)| named.contains(side))
                .map(|(_, edge)| EnumValue::from(edge))
                .collect();
                self.drawing.cell.abutting = found;
                Ok(())
            }
            "flatten" => self.flatten(),
            "well_nets" => {
                // Each n-well on the net that `connectivity` found tying
                // it, a flattened subcell's among them; one that none ties
                // on none.
                wells_named(&mut self.drawing.cell.shapes, &self.well_nets);
                Ok(())
            }
            // The cell takes no write after it, and the program writes
            // none (`Cell.freeze`).
            "freeze" => Ok(()),
            other => Err(Stop::Failed(Failure::Unread(format!(
                "no record of finish's is named {other}"
            )))),
        }
    }

    /// The statements of `kind`, in their order, as the cell records them.
    fn relaxation_records(&self, kind: Relaxed, at: bool) -> Vec<RelaxationStatement> {
        self.stated()
            .filter_map(|s| match s {
                Stated::Relaxation(r) if r.kind == kind => Some(relaxation(r, at)),
                _ => None,
            })
            .collect()
    }

    /// The dummies that the rows drew, each named `dummy1`, `dummy2`, ...,
    /// in turn, by the numbers that the module's devices and instances
    /// don't have as names, reported in the cell (`_named_dummies`).
    fn named_dummies(&mut self) -> Result<(), Stop> {
        let module = self.module;
        let taken: HashSet<&str> = crate::devices(module)
            .iter()
            .map(|d| d.name.as_str())
            .chain(instances(module).iter().map(|i| i.name.as_str()))
            .collect();
        let names = dummy_names(&taken, self.drawing.rows.dummies.len());
        let mut named = Vec::with_capacity(self.drawing.rows.dummies.len());
        for (held, name) in self.drawing.rows.dummies.iter().zip(names) {
            let mosfet = held
                .decoded()
                .map_err(|error| Failure::Unread(format!("a dummy: {error}")))?;
            named.push(Device {
                name,
                kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
                ..Default::default()
            });
        }
        self.drawing.cell.dummies.extend(named);
        Ok(())
    }

    /// The MIM capacitors and resistors whose drawing the layout turns a
    /// quarter, each once for each turn that its drawing stands at, in the
    /// order drawn, with the top plates of a capacitor's units that stand at
    /// it; in a subcell's drawing every one that it draws, at every turn,
    /// none among them (`_turned_devices`).
    pub(crate) fn turned_devices(&self) -> Result<Vec<TurnedDevice>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(Vec::new());
        };
        let named: HashSet<&str> = crate::devices(self.module)
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        let plate_layers: HashSet<&str> = self
            .rules()
            .capacitors
            .iter()
            .map(|c| c.plate.as_str())
            .collect();
        let every = self.part().is_some();
        // Each device's turns, in the order turned, and its plates at each.
        let mut turns: Vec<(String, i64, Vec<Rect>)> = Vec::new();
        let mut at: HashMap<(String, i64), usize> = HashMap::new();
        let mut turn = |name: &str, rotation: i64, own: Vec<Rect>| {
            let k = *at.entry((name.to_string(), rotation)).or_insert_with(|| {
                turns.push((name.to_string(), rotation, Vec::new()));
                turns.len() - 1
            });
            turns[k].2.extend(own);
        };
        // A row's own shapes on the plates' layers, in the order that the
        // rows' dict of them holds them.
        let plates_of = |row: &str| -> Vec<Rect> {
            view.owners
                .iter()
                .filter(|(_, owner)| owner == row)
                .map(|(k, _)| &view.shapes[*k])
                .filter(|(layer, _, _)| plate_layers.contains(layer.as_str()))
                .map(|(_, rect, _)| *rect)
                .collect()
        };
        let none = placed_rust_proto::ledare::rows::Rows::default();
        let placed_rows = view.placed.rows.as_option().unwrap_or(&none);
        for (k, row) in view.rows.iter().enumerate() {
            let Some(declared) = row.declaration.as_ref() else {
                continue;
            };
            match rows::messages::native_of(declared) {
                Native::CapacitorUnits(units) => {
                    // Each capacitor's units by their pads, which stand
                    // over their top plates.
                    let own = plates_of(&row.name);
                    let angles: HashMap<&str, i64> =
                        units.turned.iter().map(|(n, a)| (n.as_str(), *a)).collect();
                    let contacts = placed_rows
                        .rows
                        .get(k)
                        .map(|r| &r.contacts[..])
                        .unwrap_or(&[]);
                    for name in units.names() {
                        let angle = angles.get(name.as_str()).copied().unwrap_or(0);
                        if !named.contains(name.as_str()) || !(angle % 180 != 0 || every) {
                            continue;
                        }
                        let prefix = format!("{}.{name}.a.", row.name);
                        let pads: Vec<Rect> = contacts
                            .iter()
                            .filter(|c| c.name.starts_with(&prefix))
                            .map(|c| {
                                cell_tree::rect(
                                    c.shape.as_option().and_then(|s| s.rect.as_option()),
                                )
                            })
                            .collect();
                        let over: Vec<Rect> = own
                            .iter()
                            .copied()
                            .filter(|r| pads.iter().any(|p| r.overlaps(p)))
                            .collect();
                        turn(&name, angle, over);
                    }
                }
                native @ (Native::Resistors(_) | Native::Capacitors(_)) => {
                    let (turned, drawn, capacitors) = match &native {
                        Native::Capacitors(c) => (&c.turned, c.names.clone(), true),
                        Native::Resistors(r) => (
                            &r.turned,
                            r.left
                                .iter()
                                .chain(r.right.iter().flatten())
                                .cloned()
                                .collect(),
                            false,
                        ),
                        _ => continue,
                    };
                    let mut angles: HashMap<&str, i64> =
                        turned.iter().map(|(n, a)| (n.as_str(), *a)).collect();
                    // A resistor's half turn is its row's `flipped`.
                    if let Native::Resistors(r) = &native {
                        for name in &r.flipped_names {
                            angles.entry(name.as_str()).or_insert(180);
                        }
                    }
                    let mut seen: HashSet<&str> = HashSet::new();
                    for name in &drawn {
                        if !seen.insert(name.as_str()) {
                            continue;
                        }
                        let angle = angles.get(name.as_str()).copied().unwrap_or(0);
                        if named.contains(name.as_str()) && (angle % 180 != 0 || every) {
                            let own = if capacitors {
                                plates_of(&row.name)
                            } else {
                                Vec::new()
                            };
                            turn(name, angle, own);
                        }
                    }
                }
                _ => {}
            }
        }
        turns
            .into_iter()
            .map(|(device, rotation, mut plates)| {
                plates.sort();
                plates.dedup();
                Ok(TurnedDevice {
                    device,
                    rotation: int32(rotation)?,
                    mirror: false,
                    plates: plates.iter().map(rect_of).collect(),
                    ..Default::default()
                })
            })
            .collect()
    }

    /// The guard rings as the rows finally stand (`_guard_rings`): each
    /// ring's devices, those of the rows of transistors that it surrounds,
    /// and its sides' taps, its tap rows' and its columns' between them.
    fn guard_rings(&self) -> Result<Vec<GuardRing>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(Vec::new());
        };
        let by_name: HashMap<&str, &RowView> =
            view.rows.iter().map(|r| (r.name.as_str(), r)).collect();
        let row = |name: &str| {
            by_name
                .get(name)
                .copied()
                .ok_or_else(|| self.raised("KeyError", &ledare_literals::quoted(name)))
        };
        let mut found = Vec::with_capacity(view.placed.rings.len());
        for ring in &view.placed.rings {
            let top_row = row(&ring.top)?;
            let (top, bottom) = (top_row.active, row(&ring.bottom)?.active);
            let Some(CellRow::Taps(taps)) = cell_row(top_row) else {
                return Err(self.raised("AssertionError", ""));
            };
            let mut devices: BTreeSet<String> = BTreeSet::new();
            for name in &ring.rows {
                if let Some(CellRow::Transistors(t)) = cell_row(row(name)?) {
                    devices.extend(t.names().cloned());
                }
            }
            let column = |c: Rect| {
                MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: c.x0,
                    y0: bottom.y1,
                    x1: c.x1,
                    y1: top.y0,
                    ..Default::default()
                })
            };
            found.push(GuardRing {
                name: ring.name.clone(),
                net: ring.net.clone(),
                well: ring.kind == "ntap",
                devices: devices.into_iter().collect(),
                top: rect_message(&top),
                bottom: rect_message(&bottom),
                left: column(cell_tree::rect(ring.left.as_option())),
                right: column(cell_tree::rect(ring.right.as_option())),
                contact_rows: int32(int_of(&taps.contact_rows))?,
                around: ring.around.clone(),
                ..Default::default()
            });
        }
        Ok(found)
    }

    /// The tap rows as the rows finally stand (`_tap_rows`): each one's
    /// tap, its rows of contacts, as many as it states or as fit in its
    /// width, and its rail's height.
    fn tap_rows(&self) -> Result<Vec<TapRow>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(Vec::new());
        };
        let tech = &self.inputs.tech;
        let none = placed_rust_proto::ledare::rows::Rows::default();
        let placed_rows = view.placed.rows.as_option().unwrap_or(&none);
        let mut found = Vec::new();
        for (k, row) in view.rows.iter().enumerate() {
            let Some(CellRow::Taps(taps)) = cell_row(row) else {
                continue;
            };
            let Some(rail) = placed_rows.rows.get(k).and_then(|r| r.rail.as_option()) else {
                continue;
            };
            let mut count = int_of(&taps.contact_rows);
            let width = rows::native::tap_width(tech, &taps.width, !taps.around.is_empty());
            if width != 0 {
                let fit = devices::mos::contact_rows_within(tech, width)
                    .map_err(|e| self.devices_failed(e))?;
                count = count.max(fit);
            }
            let r = cell_tree::rect(rail.shape.as_option().and_then(|s| s.rect.as_option()));
            found.push(TapRow {
                tap: rect_message(&row.active),
                contact_rows: int32(count)?,
                rail_height_nm: int64(i128::from(r.y1) - i128::from(r.y0))?,
                ..Default::default()
            });
        }
        Ok(found)
    }

    /// The transistor rows as the rows finally stand, each its diffusion
    /// and its plan (`_transistor_rows`).
    fn transistor_rows(&self) -> Result<Vec<TransistorRow>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        for (extra, row) in view.placed.placed_rows.iter().zip(&view.rows) {
            let Some(plan) = extra.plan.as_option() else {
                continue;
            };
            found.push(TransistorRow {
                active: rect_message(&row.active),
                groups: row_groups(&plan.groups)?,
                symmetric: plan.symmetric,
                images: row_groups(&plan.images)?,
                up: plan.up,
                dummies: int32(plan.dummies)?,
                butted: plan.butted,
                marks: plan.marks.clone(),
                uncontacted: plan.uncontacted.clone(),
                ..Default::default()
            });
        }
        Ok(found)
    }

    /// The cuts that the rows drew alone on their layer by their size, as
    /// the rows finally stand (placement.proto's `Placed.sized_cuts`), each
    /// with what holds it: its device and terminal, or its tap's row.
    fn sized_cuts(&self) -> Result<Vec<SizedCut>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(Vec::new());
        };
        Ok(view
            .placed
            .sized_cuts
            .iter()
            .map(|s| {
                let cut = s.cut.as_option().cloned().unwrap_or_default();
                SizedCut {
                    device: s.device.clone(),
                    terminal: s.terminal.clone(),
                    cut: MessageField::some(Shape {
                        layer: cut.layer,
                        net: cut.net,
                        rect: rect_message(&cell_tree::rect(cut.rect.as_option())),
                        ..Default::default()
                    }),
                    ..Default::default()
                }
            })
            .collect())
    }

    /// The cuts that the routing's vias drew that the cell records, each
    /// via's name and its cut's layer, net and rectangle: those of the vias
    /// that statements name, then each that a via drew alone on its layer
    /// (`Own.single_vias`), once; then each cut of a head that a statement
    /// names by its pin, under the pin's name, marked `head`.
    fn named_cuts(&self) -> Result<Vec<NamedCut>, Stop> {
        let mut found = Vec::with_capacity(self.drawing.own.named_cuts.len());
        for object in self
            .drawing
            .own
            .named_cuts
            .iter()
            .chain(&self.drawing.own.single_vias)
        {
            let Object::Lowered(bytes) = object else {
                continue;
            };
            let named = build_decode::decode::<NamedCut>(bytes)
                .map_err(|error| Failure::Unread(format!("a named cut: {error}")))?;
            let cut = named.cut.as_option().cloned().unwrap_or_default();
            let record = NamedCut {
                via: named.via,
                cut: MessageField::some(Shape {
                    layer: cut.layer,
                    net: cut.net,
                    rect: rect_message(&cell_tree::rect(cut.rect.as_option())),
                    ..Default::default()
                }),
                ..Default::default()
            };
            if !found.contains(&record) {
                found.push(record);
            }
        }
        // The cuts of the rows' heads that statements name by their pins,
        // which the rows drew with one cut, as the rows finally stand
        // (placement.proto's `Placed.head_cuts`).
        if let Some(view) = RowsView::of(self)? {
            for named in &view.placed.head_cuts {
                let cut = named.cut.as_option().cloned().unwrap_or_default();
                found.push(NamedCut {
                    via: named.via.clone(),
                    cut: MessageField::some(Shape {
                        layer: cut.layer,
                        net: cut.net,
                        rect: rect_message(&cell_tree::rect(cut.rect.as_option())),
                        ..Default::default()
                    }),
                    head: true,
                    ..Default::default()
                });
            }
        }
        Ok(found)
    }

    /// The layout's statements of the same metal over part of a matched
    /// group, each once, with the groups that it may mean
    /// (`_partial_same_metal`, `_eligible`).
    fn partial_same_metal(&self) -> Result<Vec<PartialSameMetal>, Stop> {
        let equal = circuit_rust_proto::ledare::match_group::Geometry::EQUAL_METAL_COVERAGE as i32;
        let matched: Vec<(Vec<String>, bool)> = intents(self.module)
            .iter()
            .filter_map(|i| match &i.kind {
                Some(intent::Kind::Match(group)) => Some((
                    group.members.clone(),
                    group.geometry.iter().any(|g| g.to_i32() == equal),
                )),
                _ => None,
            })
            .collect();
        let whole: Vec<BTreeSet<&str>> = matched
            .iter()
            .filter(|(_, same)| *same)
            .map(|(members, _)| members.iter().map(String::as_str).collect())
            .collect();
        let mut found: Vec<&statements::SameMetal> = Vec::new();
        for s in self.stated() {
            let Stated::SameMetal(s) = s else { continue };
            let members: BTreeSet<&str> = s.members.iter().map(String::as_str).collect();
            if !s.members.iter().any(|m| statements::by_path(m))
                && !whole.contains(&members)
                && found.iter().all(|f| f.members != s.members)
            {
                found.push(s);
            }
        }
        if found.is_empty() {
            return Ok(Vec::new());
        }
        // The devices that the drawing's own rows of transistors draw.
        let mut own: BTreeSet<String> = BTreeSet::new();
        if let Some(view) = RowsView::of(self)? {
            for plan in view
                .placed
                .placed_rows
                .iter()
                .filter_map(|r| r.plan.as_option())
            {
                for g in plan.groups.iter().chain(&plan.images) {
                    if !g.device.is_empty() {
                        own.insert(g.device.clone());
                    }
                }
            }
        }
        let own: BTreeSet<&str> = own.iter().map(String::as_str).collect();
        let groups: Vec<cuts::MatchedGroup> = matched
            .iter()
            .map(|(members, same)| cuts::MatchedGroup {
                members: members.iter().map(String::as_str).collect(),
                same_metal: *same,
            })
            .collect();
        Ok(found
            .into_iter()
            .map(|s| {
                let members: BTreeSet<&str> = s.members.iter().map(String::as_str).collect();
                let eligible = match cuts::same_metal_group(&members, &groups, true, true) {
                    cuts::Meant::Part(part) => cuts::eligible_groups(&members, &part, &own)
                        .into_iter()
                        .map(|g| SameMetalGroup {
                            members: g.iter().map(|m| m.to_string()).collect(),
                            ..Default::default()
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                PartialSameMetal {
                    members: s.members.clone(),
                    scope: String::new(),
                    eligible,
                    ..Default::default()
                }
            })
            .collect())
    }

    /// Each statement that gaps between the rows are held equal, each gap
    /// measured between its rows' envelopes as the rows finally stand
    /// (`_gaps_alike`).
    fn gaps_alike(&self) -> Result<Vec<GapsAlike>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(Vec::new());
        };
        let none = placed_rust_proto::ledare::rows::Rows::default();
        let placed_rows = view.placed.rows.as_option().unwrap_or(&none);
        let envelopes: HashMap<&str, Rect> = placed_rows
            .rows
            .iter()
            .map(|r| (r.name.as_str(), cell_tree::rect(r.envelope.as_option())))
            .collect();
        let envelope = |name: &str| {
            envelopes
                .get(name)
                .copied()
                .ok_or_else(|| self.raised("KeyError", &ledare_literals::quoted(name)))
        };
        let mut found = Vec::new();
        for s in self.stated() {
            let Stated::Alike(alike) = s else { continue };
            let mut gaps = Vec::with_capacity(alike.gaps.len());
            for (upper, lower) in &alike.gaps {
                let width = i128::from(envelope(upper)?.y0) - i128::from(envelope(lower)?.y1);
                gaps.push(GapAlike {
                    upper: upper.clone(),
                    lower: lower.clone(),
                    width: int64(width)?,
                    ..Default::default()
                });
            }
            found.push(GapsAlike {
                gaps,
                why: alike.why.clone(),
                ..Default::default()
            });
        }
        Ok(found)
    }

    /// Each subcell that the cell places flattened into it, its checks
    /// passed, in their names' order (subcells.py's `flatten`); its
    /// instance removed, however the flatten ends; then what each one's
    /// Resolves a placed non-subcell child instance's binding metadata against
    /// `self.inputs.bindings` and `self.inputs.children`.
    fn resolve_placed_instance_binding(
        &self,
        instance: &str,
        cell_name: &str,
        scope: &str,
        tf: Transform,
    ) -> PlacedInstanceBinding {
        let module_name = instances(self.module)
            .iter()
            .find(|i| i.name == instance)
            .map(|i| i.module.as_str())
            .unwrap_or(cell_name);
        let mut child_field = self
            .inputs
            .bindings
            .as_ref()
            .and_then(|b| b.instances.iter().find(|ib| ib.name == instance))
            .map(|ib| ib.child_field.clone())
            .unwrap_or_default();
        let (child_target_label, child_interface_digest) =
            match draw_rows::row_cells::resolve_child_instance_readonly(
                instance,
                module_name,
                self.inputs.tech.name(),
                self.inputs.bindings.as_ref(),
                &self.inputs.children,
            ) {
                Ok(at) => {
                    let child = self.inputs.children.child(at);
                    if child_field.is_empty()
                        && let Some(binding) = child.binding()
                    {
                        child_field = binding.field.clone();
                    }
                    let target_label = match child.binding() {
                        Some(b) if !b.target_label.is_empty() => b.target_label.clone(),
                        _ => child
                            .source()
                            .strip_suffix("'s layout")
                            .unwrap_or(child.source())
                            .to_string(),
                    };
                    let digest = child
                        .binding()
                        .and_then(|b| b.expected.as_ref())
                        .map(|e| e.interface_digest.clone())
                        .filter(|d| !d.is_empty())
                        .or_else(|| child.interface().map(physical_interface::interface_digest))
                        .unwrap_or_default();
                    (target_label, digest)
                }
                Err(_) => (String::new(), String::new()),
            };
        PlacedInstanceBinding {
            instance: instance.to_string(),
            scope: scope.to_string(),
            child_field,
            child_target_label,
            child_top_cell: cell_name.to_string(),
            child_interface_digest,
            x: tf.x,
            y: tf.y,
            rotation: tf.rotation,
            mirror: tf.mirror,
            ..Default::default()
        }
    }

    /// Records provenance for this cell's own native/row shapes (classifying
    /// device terminals with [`connectivity::DeviceTerminalMatcher`] without
    /// pin-overlap fallback, and native cut-enclosure pads as
    /// `CONTRIBUTION_VIA_PAD`) and its own direct non-subcell placements before
    /// subcell flattening begins.
    fn record_own_rows_and_instances(&mut self) -> Result<(), Stop> {
        let mut owner_by_shape: HashMap<usize, String> = HashMap::new();
        let mut excluded_rail_rects: HashSet<(String, String, Rect)> = HashSet::new();
        let mut passive_units: Vec<(String, Rect)> = Vec::new();
        let mut placed_contacts: Vec<(String, String, String, String, Rect)> = Vec::new();
        let mut transistor_rows: HashMap<String, Vec<String>> = HashMap::new();
        let mut diode_rows: HashMap<String, Vec<String>> = HashMap::new();
        let mosfets = self.mosfets();
        let mosfets_by_name: HashMap<&str, &circuit_rust_proto::ledare::Mosfet> =
            mosfets.iter().map(|(n, m)| (n.as_str(), m)).collect();
        let native_range = if let Some(view) = RowsView::of(self)? {
            let [start, end, _] = self.drawing.rows.native_at;
            for u in &view.placed.passives {
                passive_units.push((u.device.clone(), cell_tree::rect(u.rect.as_option())));
            }
            if let Some(rows) = view.placed.rows.as_option() {
                for o in &rows.owners {
                    if let Ok(k) = usize::try_from(o.shape) {
                        owner_by_shape.insert(start + k, o.row.clone());
                    }
                }
                for row in &rows.rows {
                    if let Some(rail) = row.rail.as_option()
                        && let Some(shape) = rail.shape.as_option()
                    {
                        excluded_rail_rects.insert((
                            shape.layer.clone(),
                            shape.net.clone(),
                            cell_tree::rect(shape.rect.as_option()),
                        ));
                    }
                    for contact in &row.contacts {
                        if !contact.device.is_empty()
                            && !contact.terminal.is_empty()
                            && let Some(shape) = contact.shape.as_option()
                        {
                            placed_contacts.push((
                                row.name.clone(),
                                contact.device.clone(),
                                contact.terminal.clone(),
                                shape.net.clone(),
                                cell_tree::rect(shape.rect.as_option()),
                            ));
                        }
                    }
                }
            }
            // Count occurrences of each MOSFET across declared transistor rows
            // so each token expands to its exact per-occurrence finger count.
            let mut token_counts: HashMap<String, usize> = HashMap::new();
            let mut declared_mos_rows: Vec<(String, Vec<String>)> = Vec::new();
            for row in &view.rows {
                let Some(declared) = row.declaration.as_ref() else {
                    continue;
                };
                match rows::messages::native_of(declared) {
                    Native::Cell(CellRow::Transistors(t)) => {
                        let names: Vec<String> = t
                            .names()
                            .filter(|n| mosfets_by_name.contains_key(n.as_str()))
                            .cloned()
                            .collect();
                        for n in &names {
                            *token_counts.entry(n.clone()).or_default() += 1;
                        }
                        declared_mos_rows.push((row.name.clone(), names));
                    }
                    Native::Diodes(d) => {
                        diode_rows.insert(row.name.clone(), d.names.clone());
                    }
                    _ => {}
                }
            }
            for (row_name, names) in declared_mos_rows {
                let mut expanded: Vec<String> = Vec::new();
                let mut ok = true;
                for n in &names {
                    let Some(m) = mosfets_by_name.get(n.as_str()) else {
                        ok = false;
                        break;
                    };
                    let total = usize::try_from(m.fingers.max(1))
                        .unwrap_or(1)
                        .saturating_mul(usize::try_from(m.multiplier.max(1)).unwrap_or(1));
                    let occ = token_counts.get(n).copied().unwrap_or(1).max(1);
                    if total % occ != 0 {
                        ok = false;
                        break;
                    }
                    for _ in 0..(total / occ) {
                        expanded.push(n.clone());
                    }
                }
                if ok && !expanded.is_empty() {
                    transistor_rows.insert(row_name, expanded);
                }
            }
            Some(start..end)
        } else {
            None
        };
        let mut resistors: HashMap<String, &circuit_rust_proto::ledare::PdkResistor> =
            HashMap::new();
        let mut capacitors: HashMap<String, &circuit_rust_proto::ledare::PdkCapacitor> =
            HashMap::new();
        let mut diodes: HashMap<String, &circuit_rust_proto::ledare::PdkDiode> = HashMap::new();
        for dev in crate::devices(self.module) {
            match &dev.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    resistors.insert(dev.name.clone(), r);
                }
                Some(device::Kind::PdkCapacitor(c)) => {
                    capacitors.insert(dev.name.clone(), c);
                }
                Some(device::Kind::PdkDiode(d)) => {
                    diodes.insert(dev.name.clone(), d);
                }
                _ => {}
            }
        }
        let endpoint_ctx = TerminalEndpointContext {
            mosfets: mosfets.clone(),
            resistors,
            capacitors,
            diodes,
            passive_units,
            placed_contacts,
            transistor_rows,
            diode_rows,
        };
        for ring in &self.drawing.cell.guard_rings {
            for r in [
                ring.top.as_option(),
                ring.bottom.as_option(),
                ring.left.as_option(),
                ring.right.as_option(),
            ]
            .into_iter()
            .flatten()
            {
                let rect = cell_tree::rect(Some(r));
                excluded_rail_rects.insert(("m1".to_string(), ring.net.clone(), rect));
                excluded_rail_rects.insert(("li".to_string(), ring.net.clone(), rect));
            }
        }

        let recorded_contribs: HashSet<u32> = self
            .drawing
            .provenance
            .run_contributions
            .iter()
            .map(|c| c.shape_index)
            .collect();
        let recorded_owners: HashSet<u32> = self
            .drawing
            .provenance
            .layer_ownership
            .iter()
            .map(|o| o.shape_index)
            .collect();

        let own_shapes: Vec<(usize, String, String, Rect, String)> = self
            .drawing
            .cell
            .shapes
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                (
                    idx,
                    s.layer.clone(),
                    s.net.clone(),
                    cell_tree::rect(s.rect.as_option()),
                    s.scope.clone(),
                )
            })
            .collect();

        record_native_shapes_provenance(
            &mut self.drawing.provenance,
            &self.inputs.tech,
            &own_shapes,
            &recorded_contribs,
            &recorded_owners,
            |idx| {
                let in_native = native_range.as_ref().is_some_and(|r| r.contains(&idx));
                match owner_by_shape.get(&idx) {
                    Some(row_name) => ShapeOwner {
                        name: row_name.clone(),
                        is_fallback: false,
                    },
                    None => ShapeOwner {
                        name: if in_native {
                            "rows".to_string()
                        } else {
                            String::new()
                        },
                        is_fallback: true,
                    },
                }
            },
            &excluded_rail_rects,
            &endpoint_ctx,
        )?;
        self.drawing.provenance.resolve_finishing_origins();

        let direct_placements: Vec<(String, String, Transform)> = self
            .drawing
            .cell
            .placements
            .iter()
            .enumerate()
            .filter(|&(k, _)| !self.placed[k].subcell())
            .map(|(_, p)| (p.name.clone(), p.cell.clone(), crate::transform_of(p)))
            .collect();
        for (inst_name, cell_name, tf) in direct_placements {
            let binding = self.resolve_placed_instance_binding(&inst_name, &cell_name, "", tf);
            self.drawing.provenance.record_placed_instance(binding);
        }
        Ok(())
    }

    /// drawing drew of each device that its part owns counted as drawn
    /// (`_Finishing.flatten`): a device whole, all of it, but a MIM
    /// capacitor that `fingers` counted by its plates, which the `units`
    /// record put in the tally from the plates and the subcells' records.
    fn flatten(&mut self) -> Result<(), Stop> {
        self.record_own_rows_and_instances()?;
        let subcells: Vec<usize> = (0..self.placed.len())
            .filter(|&k| self.placed[k].subcell())
            .collect();
        let order: Vec<usize> = {
            let keys: Vec<&[u8]> = subcells
                .iter()
                .map(|&k| self.placed[k].name.as_bytes())
                .collect();
            flatten::order(&keys)
                .into_iter()
                .map(|at| subcells[at])
                .collect()
        };
        if order.is_empty() {
            return Ok(());
        }
        let module = self.module;
        let cell = &self.drawing.cell;
        let mut taken: HashSet<Vec<u8>> = crate::devices(module)
            .iter()
            .map(|d| d.name.clone().into_bytes())
            .chain(
                instances(module)
                    .iter()
                    .map(|i| i.name.clone().into_bytes()),
            )
            .collect();
        taken.extend(cell.dummies.iter().map(|d| d.name.clone().into_bytes()));
        let mut flattening = Flattening {
            names: flatten::Names::new(cell.placements.iter().map(|p| p.name.clone().into_bytes())),
            dummies: flatten::Dummies::new(
                cell.dummies.iter().map(dummy_key).collect::<Vec<_>>(),
                taken,
            ),
            ends: cell.end_pad_outcomes.iter().map(end_of).collect(),
            enclosures: cell
                .no_matched_enclosures
                .iter()
                .map(enclosure_of)
                .collect(),
            placed: Vec::new(),
            cells: Vec::new(),
        };
        let mut moved = 0;
        let mut ended = Ok(());
        for &k in &order {
            moved += 1;
            if let Err(stop) = self.flatten_one(k, &mut flattening) {
                ended = Err(stop);
                break;
            }
        }
        // The subcells' instances that it took removed, however it ends,
        // the blocks that they place placed after the cell's own, as
        // `Cell.place` appended them.
        let taken_out: HashSet<usize> = order[..moved].iter().copied().collect();
        let old = std::mem::take(&mut self.drawing.cell.placements);
        let old_cells = std::mem::take(&mut self.cells);
        let mut placements: Vec<Placement> = Vec::with_capacity(old.len());
        let mut cells = Vec::with_capacity(old.len());
        for (k, p) in old.iter().enumerate() {
            if !taken_out.contains(&k) {
                placements.push(p.clone());
                cells.extend(old_cells.get(k).copied());
            }
        }
        placements.extend(flattening.placed);
        cells.extend(flattening.cells);
        self.drawing.cell.placements = placements;
        self.cells = cells;
        let placed_again = instances_moved(self.drawing.rows.instances.entries(), &old, &taken_out);
        for (name, object) in placed_again {
            self.drawing.rows.instances.insert(name, object);
        }
        ended?;
        let by_name: HashMap<&str, &Device> = crate::devices(module)
            .iter()
            .map(|d| (d.name.as_str(), d))
            .collect();
        for &k in &order {
            let Some(part) = self.placed[k].part else {
                continue;
            };
            for device in &part.devices {
                // A capacitor that `fingers` counted by its plates, the
                // subcells' records among them, is in the tally already.
                if self.plated.iter().any(|(d, _)| d == device) {
                    continue;
                }
                let drawn = by_name
                    .get(device.as_str())
                    .map(|d| fingers_of(d))
                    .ok_or_else(|| self.raised("KeyError", &ledare_literals::quoted(device)))?;
                self.drawing
                    .own
                    .add_drawn(device.clone(), drawn)
                    .map_err(|_| self.raised("OverflowError", "fingers past 64 bits"))?;
            }
        }
        Ok(())
    }

    /// The subcell placed at `k` among the cell's placements moved into the
    /// cell (the crate's `move`): its shapes where it stands, each of the
    /// scope of its drawing's path, or of a block that it places its own;
    /// the blocks that it places placed again; its dummies joined to the
    /// cell's (`_join_dummies`); and its records added (`_Records.add`),
    /// each list made whole before it is added.
    fn flatten_one(&mut self, k: usize, f: &mut Flattening<'t>) -> Result<(), Stop> {
        let tree: &'t Tree = self.placed[k].tree;
        let t = self.placed[k].transform;
        let path = self.placed[k].name.clone();
        let made = &tree.cells()[0];
        let drawn = tree.geometry(0);
        // Its records as the Python holds them, read and written again.
        let sub = &as_python_writes(drawn)
            .map_err(|unturned| Stop::RaisedAs("ValueError", unturned.to_string()))?;
        f.names.remove(&path.clone().into_bytes());
        let blocks: HashSet<&[u8]> = made.instances.iter().map(|i| i.name.as_bytes()).collect();
        let scoped = |scope: &str| {
            if blocks.contains(flatten::head(scope.as_bytes())) {
                scope.to_string()
            } else {
                within(&path, scope)
            }
        };
        let name = self.name.clone();
        let overflow = || crate::overflow_in(&name);
        let moved = |rect: &Rect| t.checked_rect(rect).ok_or_else(overflow);
        let shape_offset = u32::try_from(self.drawing.cell.shapes.len())
            .map_err(|_| Stop::Failed(Failure::Unread("shapes past u32".to_string())))?;
        let mut shapes = Vec::with_capacity(drawn.shapes.len());
        for (shape, rect) in drawn.shapes.iter().zip(&made.rects) {
            shapes.push(Shape {
                layer: shape.layer.clone(),
                net: shape.net.clone(),
                rect: rect_message(&moved(rect)?),
                source: shape.source,
                relaxed_strip: shape.relaxed_strip,
                scope: scoped(&shape.scope),
                ..Default::default()
            });
        }
        self.drawing.cell.shapes.extend(shapes);
        let subcell_name = self.placed[k]
            .part
            .map(|p| p.name.clone())
            .unwrap_or_else(|| path.clone());
        let shape_count = u32::try_from(drawn.shapes.len())
            .map_err(|_| Stop::Failed(Failure::Unread("shapes past u32".to_string())))?;
        let mut block_instances: Vec<String> =
            made.instances.iter().map(|i| i.name.clone()).collect();
        block_instances.sort();
        block_instances.dedup();
        self.drawing
            .provenance
            .record_flattened_subcell(FlattenedSubcell {
                instance: path.clone(),
                subcell_name,
                x: t.x,
                y: t.y,
                rotation: t.rotation,
                mirror: t.mirror,
                shape_offset,
                shape_count,
                block_instances,
                ..Default::default()
            });
        for child in &made.instances {
            let composed = child
                .transform
                .checked_then(&t)
                .ok_or_else(|| self.overflow())?;
            if !f.names.place(child.name.clone().into_bytes()) {
                return Err(Stop::RaisedAs(
                    "CellError",
                    format!(
                        "{} already has an instance {}",
                        self.cell_name(),
                        child.name
                    ),
                ));
            }
            f.cells.push((tree, child.cell));
            f.placed.push(Placement {
                name: child.name.clone(),
                cell: tree.name(child.cell).to_string(),
                x: composed.x,
                y: composed.y,
                rotation: composed.rotation,
                mirror: composed.mirror,
                ..Default::default()
            });
        }
        // Its dummies, each joined to the cell's first of its key, its
        // fingers added, or a copy under the next free name.
        let planned: Vec<flatten::Dummy> = drawn
            .dummies
            .iter()
            .map(|d| f.dummies.place(dummy_key(d)))
            .collect();
        for (dummy, plan) in drawn.dummies.iter().zip(planned) {
            match plan {
                flatten::Dummy::Joined(at) => {
                    let theirs = match &dummy.kind {
                        Some(device::Kind::Mosfet(m)) => m.fingers,
                        _ => 0,
                    };
                    if let Some(device::Kind::Mosfet(m)) = &mut self.drawing.cell.dummies[at].kind {
                        m.fingers = int32_wide(i128::from(m.fingers) + i128::from(theirs))?;
                    }
                }
                flatten::Dummy::New(number) => {
                    let mut renamed = dummy.clone();
                    renamed.name = format!("dummy{number}");
                    if !matches!(renamed.kind, Some(device::Kind::Mosfet(_))) {
                        return Err(Stop::RaisedAs(
                            "CellError",
                            format!(
                                "dummy {} of {} is not a MOSFET",
                                renamed.name,
                                self.cell_name()
                            ),
                        ));
                    }
                    self.drawing.cell.dummies.push(renamed);
                }
            }
        }
        // Its records of its passives' turns, composed with its placement:
        // kept in a cell that is a subcell itself, and else where turned a
        // quarter; each united with the cell's of its device, turn and
        // mirror, as a capacitor drawn in part may stand in several
        // drawings.
        let turned =
            turned_moved(&sub.turned, &t, self.drawing.cell.subcell).map_err(|unmoved| {
                match unmoved {
                    Unmoved::Unturned(unturned) => {
                        Stop::RaisedAs("ValueError", unturned.to_string())
                    }
                    Unmoved::Overflow => self.overflow(),
                }
            })?;
        united(&mut self.drawing.cell.turned, turned);
        // Its strips and plates, each of its device, where its placement
        // stands them.
        let units = units_moved(&sub.passives, &t).ok_or_else(|| self.overflow())?;
        self.drawing.cell.passives.extend(units);
        // Its channels, each of its device, "" of a dummy's, where its
        // placement stands them, as its dummies join the cell's.
        let channels = units_moved(&sub.fingers, &t).ok_or_else(|| self.overflow())?;
        self.drawing.cell.fingers.extend(channels);
        // G13's findings, each line where it stands, of its drawing's scope;
        // and its outcomes, each line where it stands.
        let mut lines = Vec::with_capacity(sub.g13_lines.len());
        for finding in &sub.g13_lines {
            let line = finding.line.as_option().cloned().unwrap_or_default();
            let rect = moved(&cell_tree::rect(line.rect.as_option()))?;
            let mut held = finding.clone();
            held.line = MessageField::some(Shape {
                rect: rect_message(&rect),
                scope: scoped(&line.scope),
                ..line
            });
            lines.push(held);
        }
        self.drawing.cell.g13_lines.extend(lines);
        let mut outcomes = Vec::with_capacity(sub.g13_outcomes.len());
        for outcome in &sub.g13_outcomes {
            let line = outcome.line.as_option().cloned().unwrap_or_default();
            let rect = moved(&cell_tree::rect(line.rect.as_option()))?;
            let mut held = outcome.clone();
            held.line = MessageField::some(Shape {
                rect: rect_message(&rect),
                ..line
            });
            outcomes.push(held);
        }
        self.drawing.cell.g13_outcomes.extend(outcomes);
        // One outcome an end, of those that stood before this subcell's:
        // each where it stands, its direction as the cell reads it, of its
        // drawing's scope (`_end_pad_outcome`).
        let mut added = Vec::new();
        for outcome in &sub.end_pad_outcomes {
            let held = end_pad_moved(outcome, &t, &path).ok_or_else(|| self.overflow())?;
            if !f.ends.contains(&end_of(&held)) {
                added.push(held);
            }
        }
        f.ends.extend(added.iter().map(end_of));
        self.drawing.cell.end_pad_outcomes.extend(added);
        // Its statements of matched enclosures, once in the cell.
        let stated: Vec<NoMatchedEnclosures> = sub
            .no_matched_enclosures
            .iter()
            .filter(|s| !f.enclosures.contains(&enclosure_of(s)))
            .cloned()
            .collect();
        f.enclosures.extend(stated.iter().map(enclosure_of));
        self.drawing.cell.no_matched_enclosures.extend(stated);
        let partial = partials_moved(&sub.partial_same_metal, &path);
        self.drawing.cell.partial_same_metal.extend(partial);
        // Its scope, in its frame, and those of the subcells that it
        // flattened in turn, their paths and transforms composed with its.
        let bbox = cell_box(tree, 0).map_err(|boxless| match boxless {
            Boxless::Empty(name) => Stop::RaisedAs("CellError", format!("{name} is empty")),
            Boxless::Overflow => self.overflow(),
        })?;
        let children = sorted_names(made.instances.iter().map(|i| i.name.as_str()));
        let mut scopes = vec![SubcellScope {
            path: path.clone(),
            x: t.x,
            y: t.y,
            rotation: t.rotation,
            mirror: t.mirror,
            r#box: rect_message(&bbox),
            transistor_rows: sub.transistor_rows.clone(),
            tap_rows: sub.tap_rows.clone(),
            guard_rings: sub.guard_rings.clone(),
            least_rows: sub.least_rows.clone(),
            gaps_alike: sub.gaps_alike.clone(),
            single_cuts: sub.single_cuts.clone(),
            no_end_pads: sub.no_end_pads.clone(),
            least_widths: sub.least_widths.clone(),
            named_cuts: sub.named_cuts.clone(),
            allow_unrelated_conductors: sub.allow_unrelated_conductors.clone(),
            instances: children,
            sized_cuts: sub.sized_cuts.clone(),
            ..Default::default()
        }];
        scopes.extend(scopes_moved(&sub.subcells, &t, &path).ok_or_else(|| self.overflow())?);
        self.drawing.cell.subcells.extend(scopes);
        Ok(())
    }
}
