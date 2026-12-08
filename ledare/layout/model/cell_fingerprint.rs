// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic cell fingerprinting of a `cell_tree::Tree`: `rebuilt` strips
//! unknown protobuf fields from a cell's drawing and returns its canonical
//! wire bytes as cell.py wrote them, and `fingerprints` hashes each cell in a
//! tree bottom-up with its placed children's fingerprints via
//! `cell_library::fingerprint`.
//!
//! Shared by the matching check (`matching_check`) and the sign-off program
//! (`signoff_program`) so both compute identical cell fingerprints without
//! `signoff_program` depending on `matching_check`.

use std::fmt;

use buffa::Message;
use cell_rust_proto::ledare::{Cell as CellMessage, Rect as CellRect, cell as cell_body};
use cell_tree::Tree;

#[cfg(test)]
#[path = "cell_fingerprint_tests.rs"]
mod tests;

/// A cell in a `Tree` whose encoded message `cell_library::fingerprint`
/// refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FingerprintError {
    pub cell: String,
}

impl fmt::Display for FingerprintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the cell {} can't be fingerprinted", self.cell)
    }
}

impl std::error::Error for FingerprintError {}

/// The message of `cell` as cell.py wrote it again of the cell that
/// `from_library` made of it, which its fingerprint hashes: without the
/// fields that cell.proto doesn't name, of the cell, its geometry, its
/// drawing (shapes, placements, pins and their rectangles) and its turned
/// devices, which the Python read into its own values
/// and wrote of those; its dummies as protobuf parsed them, unknown fields
/// and all, as the Python kept each device's message.
pub fn rebuilt(cell: &CellMessage) -> Vec<u8> {
    fn rect(r: &mut buffa::MessageField<CellRect, buffa::Inline<CellRect>>) {
        if let Some(r) = r.as_option_mut() {
            r.__buffa_unknown_fields.clear();
        }
    }
    let mut cell = cell.clone();
    cell.__buffa_unknown_fields.clear();
    match &mut cell.body {
        Some(cell_body::Body::Geometry(geometry)) => {
            geometry.__buffa_unknown_fields.clear();
            for shape in &mut geometry.shapes {
                shape.__buffa_unknown_fields.clear();
                rect(&mut shape.rect);
            }
            for placement in &mut geometry.placements {
                placement.__buffa_unknown_fields.clear();
            }
            for pin in &mut geometry.pins {
                pin.__buffa_unknown_fields.clear();
                rect(&mut pin.rect);
            }
            for turned in &mut geometry.turned {
                turned.__buffa_unknown_fields.clear();
                for plate in &mut turned.plates {
                    plate.__buffa_unknown_fields.clear();
                }
            }
        }
        Some(cell_body::Body::ExternalGds(external)) => {
            external.__buffa_unknown_fields.clear();
            for pin in &mut external.pins {
                pin.__buffa_unknown_fields.clear();
                rect(&mut pin.rect);
            }
        }
        None => {}
    }
    cell.encode_to_vec()
}

/// Each cell's fingerprint of `tree`, cell.py's (`cell_library::fingerprint`)
/// of the cell that `from_library` made: of its message as the Python wrote
/// it again (`rebuilt`), then of the cells that it places, by their
/// instances' names, as Python sorts them; children first, on a stack of
/// its own.
pub fn fingerprints(tree: &Tree) -> Result<Vec<String>, FingerprintError> {
    let cells = tree.cells();
    let mut prints: Vec<Option<String>> = vec![None; cells.len()];
    for start in 0..cells.len() {
        let mut stack = vec![(start, false)];
        while let Some((at, ready)) = stack.pop() {
            if prints[at].is_some() {
                continue;
            }
            if !ready {
                stack.push((at, true));
                stack.extend(
                    (cells[at].instances.iter())
                        .filter(|i| prints[i.cell].is_none())
                        .map(|i| (i.cell, false)),
                );
                continue;
            }
            let mut named: Vec<(&str, usize)> = (cells[at].instances.iter())
                .map(|i| (i.name.as_str(), i.cell))
                .collect();
            named.sort_by(|a, b| a.0.cmp(b.0));
            let children: Vec<&str> = (named.iter())
                .map(|&(_, child)| prints[child].as_deref().unwrap_or_default())
                .collect();
            let print =
                cell_library::fingerprint(&rebuilt(tree.message(at)), &children).map_err(|_| {
                    FingerprintError {
                        cell: tree.name(at).to_owned(),
                    }
                })?;
            prints[at] = Some(print);
        }
    }
    Ok(prints.into_iter().map(Option::unwrap_or_default).collect())
}
