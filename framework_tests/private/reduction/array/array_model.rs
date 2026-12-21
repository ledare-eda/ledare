// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Try the passive reduction on a copy of a flat DUT. The caller must
//! check the planned stimuli and observations before accepting a trial.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::module;
use compile_rust_proto::ledare::sim::Fixture;
use pdk_rust_proto::ledare::Pdk;
use rc_reduction::wiring::{Source, plates::Class};

/// Which path to take in the private sizing experiment.
pub enum Trial {
    /// Ordinary wiring experiment, e.g. a circuit with transistor fingers.
    Wiring,
    /// The array model did not qualify. Keep the original cards.
    Full,
    /// The trial fixture contains new wiring.
    Reduced { loss: f64, seconds: f64 },
}

/// Select a trial for the extraction in this fixture and apply it in place.
/// The paired plan check verifies the restrictions on internal references.
pub fn apply(fixture: &mut Fixture, pdk: &Pdk) -> Trial {
    let package = fixture.testbench.get_or_insert_default();
    let mut extracted = package
        .modules
        .iter_mut()
        .filter(|m| matches!(m.body, Some(module::Body::Cards(_))));
    let dut = extracted.next().expect("an extracted block");
    assert!(extracted.next().is_none());
    let a = fixture
        .annotated
        .iter()
        .find(|m| m.module == dut.name)
        .unwrap();
    if !a.places.places.is_empty() || a.units.units.is_empty() {
        return Trial::Wiring;
    }
    let units: BTreeMap<_, _> = a
        .units
        .units
        .iter()
        .map(|u| (u.instance.clone(), u.device.clone()))
        .collect();
    assert_eq!(units.len(), a.units.units.len());
    let classes = pdk
        .capacitor_classes
        .iter()
        .map(|c| {
            let density = quantity::value_in(&c.density, "F/m^2").expect("capacitor density");
            (
                c.name.clone(),
                Class {
                    cell: c.cell.clone(),
                    extracted_cell: c.extracted_cell.clone(),
                    density,
                },
            )
        })
        .collect();
    let observed = a
        .pins
        .iter()
        .flat_map(|p| &p.points)
        .flat_map(|p| &p.nodes)
        .map(|p| p.node.clone())
        .collect();
    let source = Source {
        schematic: a.schematic.as_option().unwrap(),
        fingers: &BTreeMap::new(),
        observed: &observed,
    };
    let Some(model) = source.plates(dut, &units, &classes).unwrap() else {
        return Trial::Full;
    };
    dut.body = Some(module::Body::Cards(Box::new(model.cards)));
    Trial::Reduced {
        loss: model.loss,
        seconds: model.seconds,
    }
}
