// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tests of a break end to end share (broken_loop_test.rs and
//! broken_after_layout_test.rs), beside a stage compiled and solved as a
//! pool's (`spec_solved_testing`): the OTA's `in_use` fixture of a pool's
//! first round, and the loop gain at a break, as the runner decodes it.

use std::collections::BTreeMap;

use buffa::{Inline, MessageField};
use compile_rust_proto::ledare::sim::Fixture;
use quantity_rust_proto::ledare::Quantity;
use simulations_rust_proto::ledare::sim::StageSimulation;
use spec_decode::stages::Stages;
use spec_solved_testing::{compile_inputs, result};

pub fn hertz(value: f64) -> MessageField<Quantity, Inline<Quantity>> {
    MessageField::some(Quantity {
        value: Some(value),
        unit: Some("Hz".to_string()),
        ..Default::default()
    })
}

/// The OTA's `in_use` fixture of `pdk`'s pool whose first round's files
/// `key` names, which its `loop`, a LoopGain, measures on alone, and a
/// nominal condition of a call on it, of its first round's compile inputs
/// of that type.
pub fn in_use(
    arguments: &BTreeMap<String, Vec<String>>,
    key: &str,
    pdk: &str,
) -> (Fixture, StageSimulation) {
    let inputs = compile_inputs(arguments, key, pdk, "loop_gain_compile_inputs.binpb");
    assert_eq!(inputs.fixtures.len(), 1, "{pdk}: the loop's fixtures");
    for call in &inputs.calls {
        let condition = call.condition.as_option().expect("a condition");
        if condition.sample != 0 {
            continue;
        }
        let fixture = inputs.fixtures[&call.fixture].clone();
        let planned = StageSimulation {
            invocation: String::new(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(condition.clone()),
            ..Default::default()
        };
        return (fixture, planned);
    }
    panic!("no call on the in_use fixture of {pdk}");
}

/// The loop gain at the break of simulation `position`, its real and
/// imaginary parts, as the runner decodes it.
pub fn loop_gain(stages: &Stages, position: u32) -> (Vec<f64>, Vec<f64>) {
    let found = result(stages, position);
    let [analysis] = found.analyses.as_slice() else {
        panic!("one analysis");
    };
    assert!(analysis.voltages.is_empty() && analysis.currents.is_empty());
    let broken = analysis.broken.as_option().expect("T");
    assert_eq!(
        broken.real.len() as u64,
        analysis.plot.as_option().expect("a plot").points
    );
    (broken.real.clone(), broken.imaginary.clone())
}
