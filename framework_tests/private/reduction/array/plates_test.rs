// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compare two extractions of the same eight-bit array, with its original
//! wiring and with the candidate wiring. Drive all ten signal ports.

use std::fs;

use array_model::Trial;
use circuit_rust_proto::ledare::{Cards, cards::card::Element, module};
use pdk_rust_proto::ledare::Pdk;
use spec_solved_testing::{arguments, of};

mod ac;

use ac::{N, dut, gain, measure, weighing};

const PORTS: [&str; 10] = ["top", "b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "bd"];

// Only a unit's connections may change. In particular keep its name,
// model, dimensions and order, which the mismatch calculation relies on.
fn devices(cards: &Cards) -> Cards {
    let mut devices = cards.clone();
    devices.cards.retain_mut(|card| {
        if let Some(Element::Device(device)) = &mut card.element {
            assert_eq!(device.nets.len(), 2);
            device.nets.clear();
            true
        } else {
            false
        }
    });
    devices
}

fn main() {
    let args = arguments();
    for pdk in &args["pdk"] {
        let descriptor: Pdk =
            build_decode::decode(&fs::read(of(&args, "descriptor", pdk)).unwrap()).unwrap();
        let (mut stage, hz) = weighing(&of(&args, "stage", pdk));
        let original = dut(&mut stage).clone();
        let Some(module::Body::Cards(input)) = &original.body else {
            panic!("an extraction")
        };
        let before = circuit_cards::nodes(&original, input).len();
        let old_devices = devices(input);
        assert_eq!(old_devices.cards.len(), 256);
        let frequencies = [hz, 10. * hz, 100. * hz, 1000. * hz];
        assert_eq!(frequencies[0], 1e6);
        let full = measure(&args, pdk, &stage, "full", frequencies);

        let Trial::Reduced { loss, seconds } =
            array_model::apply(&mut stage.fixtures[0], &descriptor)
        else {
            panic!("reduce this array")
        };
        assert!(loss <= 0.005 && seconds <= 6e-13);
        let module = dut(&mut stage);
        let Some(module::Body::Cards(output)) = &module.body else {
            panic!("an extraction")
        };
        let after = circuit_cards::nodes(module, output).len();
        assert_eq!(old_devices, devices(output));
        assert!(after * 2 <= before && output.cards.len() * 2 <= input.cards.len());
        println!(
            "{pdk} {before} to {after} nodes, {} to {} cards, relative loss error {loss:.5e}, {:.4} ps",
            input.cards.len(),
            output.cards.len(),
            seconds * 1e12
        );
        let coarse = measure(&args, pdk, &stage, "coarse", frequencies);
        let gain_change = (gain(&full[0]) - gain(&coarse[0])).abs();
        println!("Gain change {gain_change:.5e}");
        assert!(gain_change < 1e-6);
        for (k, hz) in frequencies.iter().enumerate() {
            let mut impedance = 0_f64;
            let mut admittance = 0_f64;
            for j in 0..N {
                let d = full[k][j][j];
                let r = d.driving_ohms();
                assert!(r.is_finite() && r > 0.);
                let delta = (coarse[k][j][j].driving_ohms() / r - 1.).abs();
                assert!(delta.is_finite());
                impedance = impedance.max(delta);
                for i in 0..N {
                    let a = full[k][i][j];
                    let b = coarse[k][i][j];
                    let delta = (a.re - b.re).hypot(a.im - b.im) / d.re.hypot(d.im);
                    assert!(delta.is_finite());
                    admittance = admittance.max(delta);
                }
            }
            println!(
                "{hz} Hz, max relative change in driving resistance {impedance:.6e}, max |delta Yij|/|Yjj| {admittance:.6e}"
            );
            // At 1 MHz loss on small plates can disappear into roundoff.
            // At high frequencies distributed wiring matters. Check the
            // low-frequency resistance separately from the AC response.
            if *hz == 10e6 {
                assert!(impedance < 0.01);
            }
            assert!(admittance < 0.005);
        }
    }
}
