// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Try the same wiring selection as a reduced child on a standalone
//! block under test. Only the private sizing experiment calls this.

use std::collections::BTreeSet;

use circuit_rust_proto::ledare::module;
use dut_rust_proto::ledare::dut::BlockUnderTest;
pub use reduction_model::Level;

/// Use the original coupling test inputs only when the pool cannot read
/// the table. Otherwise rebuild it from the candidate's actual cards.
pub fn reduce(block: &mut BlockUnderTest, coupling: bool, level: Level, held: &BTreeSet<String>) {
    let fixture = block.dut.as_option_mut().unwrap();
    let package = fixture.testbench.as_option_mut().unwrap();
    let mut list = package
        .modules
        .iter_mut()
        .filter(|m| matches!(m.body, Some(module::Body::Cards(_))));
    let dut = list.next().expect("expected an extraction");
    assert!(list.next().is_none());
    assert_eq!(dut.name, package.top);
    let annotation = fixture.annotated.iter().find(|a| a.module == dut.name);
    let trial = reduction_model::reduce(dut, annotation, &block.pdk, level, held).unwrap();
    if let Some((_, cards)) = trial.replacement {
        dut.body = Some(module::Body::Cards(Box::new(cards)));
    }
    if coupling {
        block.coupling =
            dut_records::coupling::wiring_coupling(&fixture.testbench, block.schematic.as_option())
                .unwrap();
    }
    block.report.get_or_insert_default().resting.push(format!(
        "RC sizing experiment {} Keep the original extraction for sign-off.",
        trial.note
    ));
}
