// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Main entry points [`resolve`] and [`resolve_connectivity`]: validate
//! connectivity alone (without symbols or picture checks) or resolve a full
//! [`SceneInput`] into per-part pin connectivity and a [`scene_proto::Scene`].

use buffa::{EnumValue, MessageField};
use scene_rust_proto::ledare::schematic as scene_proto;

use crate::check::{ResolvedLabelKind, check_connectivity, check_scene};
use crate::input::{
    Connectivity, ConnectivityInput, DeviceKind, GeometryError, PartKind, SceneInput,
};
use crate::notes::compute_notes;

/// Validates and resolves pin connectivity from statements and electrical pin
/// tables alone, without requiring symbols, transforms, or picture checks.
///
/// Used by circuit-only callers (`ScriptGenerator`, bench runner, and
/// `hooks_spec`) that build circuits or testbenches without drawing a picture.
pub fn resolve_connectivity(input: &ConnectivityInput) -> Result<Connectivity, Vec<GeometryError>> {
    check_connectivity(input)
}

/// Result of resolving a schematic or bench fixture picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// Per-part pin connectivity in `input.parts` order:
    /// `(part_name, vec![(pin_name, net_name), ...])`, with pins in symbol pin
    /// order.
    pub pin_nets: Vec<(String, Vec<(String, String)>)>,
    /// The resolved protobuf [`scene_proto::Scene`], including style notes.
    pub scene: scene_proto::Scene,
}

/// Validates and resolves `input` into both pin connectivity and a
/// [`scene_proto::Scene`].
pub fn resolve(input: &SceneInput) -> Result<Resolved, Vec<GeometryError>> {
    let checked = check_scene(input)?;
    let notes = compute_notes(&checked);

    let symbols: Vec<scene_proto::NamedSymbol> = checked
        .used_symbols
        .iter()
        .map(|(id, sym)| scene_proto::NamedSymbol {
            id: id.clone(),
            symbol: MessageField::some(sym.clone()),
            ..Default::default()
        })
        .collect();

    let mut parts_proto = Vec::with_capacity(checked.parts.len());
    let mut pin_nets_out = Vec::with_capacity(checked.parts.len());

    for (idx, part) in checked.parts.iter().enumerate() {
        let part_in = &input.parts[idx];
        let mut resolved_pins = Vec::with_capacity(part.pins.len());
        for (pin_i, pin) in part.pins.iter().enumerate() {
            let net = checked.pin_nets[idx][pin_i].1.clone();
            resolved_pins.push(scene_proto::ResolvedPin {
                name: pin.name.clone(),
                at: MessageField::some(pin.at.to_proto()),
                direction: EnumValue::from(pin.direction.to_proto()),
                net,
                ..Default::default()
            });
        }
        parts_proto.push(scene_proto::ScenePart {
            name: part.name.clone(),
            kind: part.kind.as_str().to_string(),
            symbol_id: part.symbol_id.clone(),
            at: MessageField::some(part.transform.at.to_proto()),
            flip: part.transform.flip,
            turn: part.transform.turn.degrees(),
            r#box: MessageField::some(part.box_world.to_proto()),
            text_room: MessageField::some(part.text_room_world.to_proto()),
            pins: resolved_pins,
            device_class: part_in.device_class.clone(),
            size_text: part_in.size_text.clone(),
            size_formula: part_in.size_formula.clone(),
            child_module: part_in.child_module.clone(),
            doc: part_in.doc.clone(),
            source: part_in
                .source
                .map(|s| MessageField::some(s.to_proto()))
                .unwrap_or_default(),
            ..Default::default()
        });
        pin_nets_out.push((part.name.clone(), checked.pin_nets[idx].clone()));
    }

    let wires_proto: Vec<scene_proto::SceneWire> = checked
        .wires
        .iter()
        .map(|w| scene_proto::SceneWire {
            net: w.net.clone(),
            points: w.points.iter().map(|p| p.to_proto()).collect(),
            source: w
                .source
                .map(|s| MessageField::some(s.to_proto()))
                .unwrap_or_default(),
            ..Default::default()
        })
        .collect();

    let junctions_proto: Vec<scene_proto::SceneJunction> = checked
        .junctions
        .iter()
        .map(|j| scene_proto::SceneJunction {
            net: j.net.clone(),
            at: MessageField::some(j.at.to_proto()),
            degree: j.degree,
            ..Default::default()
        })
        .collect();

    let labels_proto: Vec<scene_proto::SceneLabel> = checked
        .labels
        .iter()
        .filter(|l| !l.implicit)
        .map(|l| {
            let kind = match l.kind {
                ResolvedLabelKind::Net => scene_proto::LabelKind::NET,
                ResolvedLabelKind::Supply => scene_proto::LabelKind::SUPPLY,
                ResolvedLabelKind::Ground => scene_proto::LabelKind::GROUND,
            };
            scene_proto::SceneLabel {
                net: l.net.clone(),
                at: MessageField::some(l.at.to_proto()),
                kind: EnumValue::from(kind),
                side: EnumValue::from(l.side.to_proto()),
                pin: l
                    .pin
                    .as_ref()
                    .map(|p| MessageField::some(p.to_proto()))
                    .unwrap_or_default(),
                stub_from: l
                    .stub_from
                    .map(|p| MessageField::some(p.to_proto()))
                    .unwrap_or_default(),
                has_stub: l.stub_from.is_some(),
                elbow: l.elbow,
                source: l
                    .source
                    .map(|s| MessageField::some(s.to_proto()))
                    .unwrap_or_default(),
                ..Default::default()
            }
        })
        .collect();

    let flags_proto: Vec<scene_proto::SceneFlag> = checked
        .flags
        .iter()
        .map(|f| scene_proto::SceneFlag {
            port: f.port.clone(),
            direction: EnumValue::from(f.direction.to_proto()),
            symbol_id: f.symbol_id.clone(),
            at: MessageField::some(f.at.to_proto()),
            facing: EnumValue::from(f.facing.to_proto()),
            r#box: MessageField::some(f.box_world.to_proto()),
            pin: f
                .pin
                .as_ref()
                .map(|p| MessageField::some(p.to_proto()))
                .unwrap_or_default(),
            stub_from: f
                .stub_from
                .map(|p| MessageField::some(p.to_proto()))
                .unwrap_or_default(),
            has_stub: f.stub_from.is_some(),
            source: f
                .source
                .map(|s| MessageField::some(s.to_proto()))
                .unwrap_or_default(),
            ..Default::default()
        })
        .collect();

    // Note: use `=` (present in bundled Roboto v2.138 Regular/Bold) rather than
    // U+2192 `→` (absent from Roboto v2.138, which would render as `.notdef` in
    // `schematic_png`). Only append `(unless drawn)` when at least one device
    // of a listed kind actually draws an explicit bulk/body terminal.
    let has_explicit_pmos_bulk = checked
        .parts
        .iter()
        .any(|p| p.kind == PartKind::Device(DeviceKind::Pmos) && p.symbol_id != "device:pmos_3t");
    let has_explicit_nmos_bulk = checked
        .parts
        .iter()
        .any(|p| p.kind == PartKind::Device(DeviceKind::Nmos) && p.symbol_id != "device:nmos_3t");
    let has_explicit_resistor_body = checked.parts.iter().any(|p| {
        p.kind == PartKind::Device(DeviceKind::Resistor) && p.symbol_id != "device:resistor_2t"
    });
    let has_drawn_bulk_exception = (checked.implicit_pmos_bulk.is_some() && has_explicit_pmos_bulk)
        || (checked.implicit_nmos_bulk.is_some() && has_explicit_nmos_bulk)
        || (checked.implicit_resistor_body.is_some() && has_explicit_resistor_body);
    let exception_suffix = if has_drawn_bulk_exception {
        " (unless drawn)"
    } else {
        ""
    };

    let mut legend = Vec::new();
    let mut bulk_entries = Vec::new();
    if let Some(p_net) = checked.implicit_pmos_bulk.as_deref() {
        bulk_entries.push(format!("PMOS = {p_net}"));
    }
    if let Some(n_net) = checked.implicit_nmos_bulk.as_deref() {
        bulk_entries.push(format!("NMOS = {n_net}"));
    }
    if let Some(r_net) = checked.implicit_resistor_body.as_deref() {
        bulk_entries.push(format!("R = {r_net}"));
    }
    if !bulk_entries.is_empty() {
        let prefix = if checked.implicit_pmos_bulk.is_none() && checked.implicit_nmos_bulk.is_none()
        {
            "Body"
        } else {
            "Bulk"
        };
        legend.push(format!(
            "{prefix}: {}{exception_suffix}",
            bulk_entries.join(", ")
        ));
    }
    if input.sizes_in_um {
        legend.push("W/L in µm".to_string());
    }

    let scene = scene_proto::Scene {
        module: input.module.clone(),
        source_path: input.source_path.clone(),
        doc: input.doc.clone(),
        symbols,
        parts: parts_proto,
        wires: wires_proto,
        junctions: junctions_proto,
        labels: labels_proto,
        flags: flags_proto,
        notes,
        legend,
        ..Default::default()
    };

    Ok(Resolved {
        pin_nets: pin_nets_out,
        scene,
    })
}
