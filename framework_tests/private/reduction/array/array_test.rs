// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compare the five-bit CDAC with a lumped, device-free fit.

use std::f64::consts::TAU;

use circuit_rust_proto::ledare::{cards::card::Element, module};
use rc_reduction::{Policy, ports::model, reduce};
use spec_solved_testing::{arguments, of};

mod ac;

use ac::{GROUND, Matrix, N, dut, gain, measure, weighing};

const PORTS: [&str; 7] = ["top", "b0", "b1", "b2", "b3", "b4", "bd"];

fn compare(hz: f64, full: &Matrix, fitted: &Matrix) {
    let mut worst = 0.0_f64;
    let mut loss = 0.0_f64;
    for (j, row) in full.iter().enumerate() {
        let d = row[j];
        loss = loss.max((d.driving_ohms() - fitted[j][j].driving_ohms()).abs());
        for i in 0..N {
            let a = full[i][j];
            let b = fitted[i][j];
            worst = worst.max((a.re - b.re).hypot(a.im - b.im) / d.re.hypot(d.im));
        }
    }
    println!(
        "{hz} Hz, full gain {:.12}, fitted {:.12}, max |delta Yij|/|Yjj| {worst:.6e}, max driving resistance error {loss:.6e} ohm",
        gain(full),
        gain(fitted)
    );
}

fn main() {
    let args = arguments();
    for pdk in &args["pdk"] {
        let (mut stage, hz) = weighing(&of(&args, "stage", pdk));
        // Check the sensitivity of the driving resistance to cancellation
        // at low frequency and distributed wiring effects at high frequency.
        let frequencies = [hz, hz * 10.0, hz * 100.0, hz * 1000.0];
        let full = measure(&args, pdk, &stage, "full", frequencies);
        let module = dut(&mut stage);
        let ports: Vec<_> = module.ports.iter().map(|p| p.name.clone()).collect();
        let Some(module::Body::Cards(cards)) = &mut module.body else {
            panic!("extracted cards")
        };
        println!("{pdk} full extraction {} cards", cards.cards.len());
        **cards = reduce(cards, &ports, Policy::Threshold(f64::MAX))
            .unwrap()
            .cards;
        assert!(
            !cards
                .cards
                .iter()
                .any(|card| matches!(card.element, Some(Element::Resistor(_))))
        );
        let [shorted] = measure(&args, pdk, &stage, "shorted", [hz]);
        let loss_ratio = shorted
            .iter()
            .enumerate()
            .map(|(i, row)| (row[i].re / row[i].im).abs())
            .fold(0.0, f64::max);
        println!("{pdk} at {hz} Hz, shorted max |Re(Yii) / Im(Yii)| {loss_ratio:.6e}");
        println!("{pdk} at {hz} Hz, K (fF) in order {PORTS:?}");
        let k: Vec<Vec<_>> = shorted
            .iter()
            .map(|row| row.iter().map(|y| y.im / (TAU * hz)).collect())
            .collect();
        for row in &k {
            println!("{:?}", row.iter().map(|v| v * 1e15).collect::<Vec<_>>());
        }
        let ohms = full
            .each_ref()
            .map(|y| (0..N).map(|i| y[i][i].driving_ohms()).collect::<Vec<_>>());
        for (f, values) in frequencies.iter().zip(&ohms) {
            println!("{f} Hz, full driving resistance (ohms) {values:?}");
        }
        let fitted = model(&PORTS.map(String::from), GROUND, &k, &ohms[0])
            .unwrap_or_else(|error| panic!("{pdk} cannot fit a passive network: {error}"));
        println!("Fitted network {} cards", fitted.cards.len());
        for card in &fitted.cards {
            if let Some(Element::Resistor(r)) = &card.element {
                println!("{} series resistor {} ohm", r.nets[0], r.value);
            }
        }
        // The lumped model has no physical devices. Drop all of their
        // annotations, including the extracted MIM pools and schematic.
        stage.fixtures[0].annotated.clear();
        stage.estimates.clear();
        dut(&mut stage).body = Some(module::Body::Cards(Box::new(fitted)));
        let candidate = measure(&args, pdk, &stage, "fitted", frequencies);
        for (i, f) in frequencies.iter().enumerate() {
            compare(*f, &full[i], &candidate[i]);
        }
    }
}
