// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the views of scenes alone of one part of every kind that the
//! renderer draws, each device's symbol and a child block's box, and of a
//! module with rails, whose MOSFETs' and resistor's bulk is implicit, of
//! symbols of their own, which the script's tests
//! read (schematic_view_test.mjs): its annotations' leaders end on each
//! part's drawn strokes.
//!
//! ```text
//! part_kinds_fixture --output=<fragment.html>
//! ```

use std::process::ExitCode;

use schematic_geometry::symbol_proto::Symbol;
use schematic_geometry::{
    DeviceKind, GridPoint, LabelAt, LabelInput, PartInput, PartKind, PinRef, PortDirection,
    PortInput, PortRole, PortSpec, SceneInput, default_box, device_symbol, implicit_bulk_symbol,
    resistor_implicit_body_symbol, resolve,
};

/// A label of a net of its own at each pin of each part, `(name, symbol)`,
/// so that every pin is on a net.
fn labels(parts: &[(String, Symbol)]) -> Vec<LabelInput> {
    parts
        .iter()
        .flat_map(|(part, symbol)| {
            symbol.pins.iter().map(move |pin| LabelInput {
                net: format!("{part}_{}", pin.name),
                at: LabelAt::Pin(PinRef {
                    part: part.clone(),
                    pin: pin.name.clone(),
                }),
                side: None,
                source: None,
            })
        })
        .collect()
}
use schematic_view::html::{Height, SceneOptions};
use schematic_view::render_scene;

/// A part of `kind` named `name` at the `index`th place of the grid.
fn part(name: &str, kind: PartKind, index: i32) -> PartInput {
    PartInput {
        name: name.to_owned(),
        kind,
        symbol_id: None,
        symbol: None,
        expected_ports: None,
        at: GridPoint::new(6 + (index % 5) * 14, 6 + (index / 5) * 14),
        flip: false,
        turn: 0,
        device_class: if matches!(kind, PartKind::Instance) {
            String::new()
        } else {
            "core".to_owned()
        },
        size_text: String::new(),
        size_formula: String::new(),
        child_module: if matches!(kind, PartKind::Instance) {
            "child".to_owned()
        } else {
            String::new()
        },
        doc: String::new(),
        source: None,
    }
}

fn run() -> Result<(), String> {
    let mut output = None;
    for argument in std::env::args().skip(1) {
        match argument.strip_prefix("--output=") {
            Some(value) => output = Some(value.to_owned()),
            None => return Err(format!("{argument}: unknown argument")),
        }
    }
    let output = output.ok_or("--output is required")?;
    let kinds = [
        DeviceKind::Nmos,
        DeviceKind::Pmos,
        DeviceKind::Npn,
        DeviceKind::Pnp,
        DeviceKind::Resistor,
        DeviceKind::Capacitor,
        DeviceKind::Diode,
        DeviceKind::Vsource,
        DeviceKind::Isource,
        DeviceKind::Inductor,
        DeviceKind::IdealResistor,
        DeviceKind::Switch,
        DeviceKind::Vcvs,
        DeviceKind::Vccs,
    ];
    let mut parts: Vec<PartInput> = Vec::new();
    let mut symbols: Vec<(String, Symbol)> = Vec::new();
    for kind in kinds {
        let index = i32::try_from(parts.len()).unwrap_or(0);
        parts.push(part(kind.as_str(), PartKind::Device(kind), index));
        symbols.push((kind.as_str().to_owned(), device_symbol(kind)));
    }
    let ports = [
        PortSpec::new("a", PortDirection::Input, PortRole::Signal),
        PortSpec::new("y", PortDirection::Output, PortRole::Signal),
    ];
    let index = i32::try_from(parts.len()).unwrap_or(0);
    let mut block = part("block", PartKind::Instance, index);
    let boxed = default_box(&ports).map_err(|errors| format!("{errors:?}"))?;
    block.symbol = Some(boxed.clone());
    block.expected_ports = Some(vec!["a".to_owned(), "y".to_owned()]);
    parts.push(block);
    symbols.push(("block".to_owned(), boxed));
    let resolved = resolve(&SceneInput {
        module: "parts".to_owned(),
        parts,
        labels: labels(&symbols),
        ..Default::default()
    })
    .map_err(|errors| format!("{errors:?}"))?;
    // Of a module with rails, its MOSFETs' and its resistor's bulk is
    // implicit, of symbols of their own.
    let rail = |name: &str, role: PortRole| PortInput {
        name: name.to_owned(),
        direction: PortDirection::Inout,
        role,
        at: None,
        no_connect: false,
        source: None,
    };
    let three: Vec<(String, Symbol)> = [DeviceKind::Nmos, DeviceKind::Pmos]
        .into_iter()
        .filter_map(|kind| implicit_bulk_symbol(kind).map(|s| (format!("{}_3t", kind.as_str()), s)))
        .chain([("resistor_3t".to_owned(), resistor_implicit_body_symbol())])
        .collect();
    // The rails on the MOSFETs' sources.
    let mut railed_labels = labels(&three);
    for label in &mut railed_labels {
        match label.net.as_str() {
            "nmos_3t_s" => label.net = "vss".to_owned(),
            "pmos_3t_s" => label.net = "vdd".to_owned(),
            _ => {}
        }
    }
    let railed = resolve(&SceneInput {
        module: "railed".to_owned(),
        labels: railed_labels,
        ports: vec![rail("vdd", PortRole::Supply), rail("vss", PortRole::Ground)],
        parts: [DeviceKind::Nmos, DeviceKind::Pmos, DeviceKind::Resistor]
            .into_iter()
            .enumerate()
            .map(|(i, kind)| {
                part(
                    &format!("{}_3t", kind.as_str()),
                    PartKind::Device(kind),
                    i32::try_from(i).unwrap_or(0),
                )
            })
            .collect(),
        ..Default::default()
    })
    .map_err(|errors| format!("{errors:?}"))?;
    let options = SceneOptions {
        height: Height::Pixels(400),
        probe_group: "parts@test".to_owned(),
        ..SceneOptions::default()
    };
    let views = [
        render_scene(&resolved.scene, "kinds", &options)?,
        render_scene(&railed.scene, "railed", &options)?,
    ];
    std::fs::write(&output, views.concat()).map_err(|error| format!("{output}: {error}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("part_kinds_fixture: {why}");
            ExitCode::FAILURE
        }
    }
}
