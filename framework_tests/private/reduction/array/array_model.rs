// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Try the passive reduction on a copy of a flat DUT. The caller must
//! check the planned stimuli and observations before accepting a trial.

use circuit_rust_proto::ledare::module;
use compile_rust_proto::ledare::sim::Fixture;
use pdk_rust_proto::ledare::Pdk;
use reduction_model::Array;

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
    match reduction_model::array(dut, a, pdk).unwrap() {
        Array::Other => Trial::Wiring,
        Array::Full => Trial::Full,
        Array::Reduced(model) => {
            dut.body = Some(module::Body::Cards(Box::new(model.cards)));
            Trial::Reduced {
                loss: model.loss,
                seconds: model.seconds,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use circuit_rust_proto::ledare::{
        Cards, Device, Module, Mosfet, Netlist, PdkCapacitor, PdkResistor, cards,
        cards::card::Element, device,
    };
    use compile_rust_proto::ledare::sim::{Annotated, Place, Unit};

    // The synthetic fixtures have a varying passive and two extracted cells.
    // Only the first cell has a unit annotation.
    fn trial(first: device::Kind, second: device::Kind, placed: bool) -> Trial {
        let mut f = Fixture::default();
        let mut a = Annotated {
            module: "dut".into(),
            ..Default::default()
        };
        a.schematic.get_or_insert_default().modules.push(Module {
            name: "dut".into(),
            body: Some(module::Body::from(Netlist {
                devices: vec![
                    Device {
                        kind: Some(first),
                        ..Default::default()
                    },
                    Device {
                        kind: Some(second),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            })),
            ..Default::default()
        });
        if placed {
            a.places
                .get_or_insert_default()
                .places
                .push(Place::default());
        }
        a.units.get_or_insert_default().units.push(Unit {
            instance: "X1".into(),
            ..Default::default()
        });
        f.annotated.push(a);
        let cards = Cards {
            cards: ["X1", "X2"]
                .into_iter()
                .map(|name| cards::Card {
                    name: name.into(),
                    element: Some(Element::from(cards::Device::default())),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        f.testbench.get_or_insert_default().modules.push(Module {
            name: "dut".into(),
            body: Some(module::Body::from(cards)),
            ..Default::default()
        });
        let saved = f.clone();
        let trial = apply(&mut f, &Pdk::default());
        assert_eq!(f, saved);
        trial
    }

    #[test]
    fn mismatch_annotations_are_not_a_device_inventory() {
        let plate = || {
            device::Kind::from(PdkCapacitor {
                device_class: "varying".into(),
                ..Default::default()
            })
        };
        let resistor = || device::Kind::from(PdkResistor::default());
        assert!(matches!(
            trial(resistor(), resistor(), false),
            Trial::Wiring
        ));
        assert!(matches!(
            trial(plate(), device::Kind::from(Mosfet::default()), true),
            Trial::Wiring
        ));
        assert!(matches!(trial(plate(), resistor(), false), Trial::Wiring));
        assert!(matches!(
            trial(
                plate(),
                device::Kind::from(PdkCapacitor {
                    device_class: "fixed".into(),
                    ..Default::default()
                }),
                false
            ),
            Trial::Full
        ));
    }
}
