// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a program that reads a PDK's sign-off file takes of it, as
//! signoff.py's `load` took it: the file whole, refused where it answers a
//! hazard that the descriptor holds (`whole`), which the diode bias's and
//! the resistor currents' programs share, and which the voltage check's
//! program, which reads no sign-off file, doesn't link.

use pdk_rust_proto::ledare::Pdk;
use signoff_readings::{Class, Raised};

/// The descriptor's answers that a sign-off file mustn't answer, as
/// pdk.py's `IN_DESCRIPTOR` names them, and whether `found` answers each.
fn in_descriptor(found: &signoff_rust_proto::ledare::Signoff) -> [(&'static str, bool); 4] {
    [
        ("tap_distance", found.tap_distance.is_set()),
        ("voltages", found.voltages.is_set()),
        ("electromigration", found.electromigration.is_set()),
        ("matched_cuts", found.matched_cuts.is_set()),
    ]
}

/// `answers`, a PDK's sign-off file, refused as signoff.py's `whole`
/// refuses one that answers a hazard that the descriptor holds, of
/// `descriptor`'s PDK: a PdkError.
pub fn whole(
    descriptor: &Pdk,
    answers: &signoff_rust_proto::ledare::Signoff,
) -> Result<(), Raised> {
    let misplaced: Vec<String> = in_descriptor(answers)
        .into_iter()
        .filter(|(_, set)| *set)
        .map(|(field, _)| {
            format!(
                "{name}_signoff.txtpb answers {field}, which programs that draw or simulate \
                 read: answer it in {name}.txtpb",
                name = descriptor.name
            )
        })
        .collect();
    if misplaced.is_empty() {
        Ok(())
    } else {
        Err(Raised::new(Class::PdkError, misplaced.join("; ")))
    }
}
