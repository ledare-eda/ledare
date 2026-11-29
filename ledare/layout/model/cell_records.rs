// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A cell's records written in Rust (proposals/done/layout_in_rust.md, step 2;
//! decisions/layout_library.md, the step-2 entry): `Geometry`'s fields
//! after its drawing, the dummies, the statements and the rows' records
//! (cell.proto), as protobuf writes them deterministically, which cell.py's
//! `Cell._records` writes while Python draws; and the cells of a library
//! that another layout drew, a child's, written back as they were read,
//! never decoded and written again, but for a cell where the library's
//! merge changes a shape's source, even of two shapes within the cell, which
//! the drawing program writes again with the merged sources, its records by
//! `records` (draw's finishing_files.rs, `library`).
//!
//! buffa writes a message's fields in their numbers' order, each set field
//! once, a repeated scalar packed, a double by its bits, a message present
//! where it is set, empty or not, as protobuf's deterministic writing does.
//! cell.proto holds no map, which deterministic writing writes in its keys'
//! order and a buffa crate of `ordered_maps` too; a map added to it takes
//! that. cell_tree_test.py holds every record kind's bytes to protobuf's, on
//! every cells file and on seeded records. cell.py's `_records` stays the
//! writer of the cells that Python draws, through the extension, until step
//! 17, when the drawing program writes them all.

use buffa::Message;
use cell_rust_proto::ledare::Geometry;
use cell_tree::Tree;

#[cfg(test)]
#[path = "cell_records_tests.rs"]
mod tests;

/// The records of `geometry`, its fields after its drawing, as protobuf
/// writes them deterministically (`Cell._records`): buffa's encoding of the
/// geometry with its drawing, its shapes, placements and pins, left out of
/// it while it writes, and put back, whether it writes or refuses.
///
/// # Errors
///
/// buffa's, where the records are more than the 2 GiB less a byte that a
/// protobuf message holds.
pub fn records(geometry: &mut Geometry) -> Result<Vec<u8>, buffa::EncodeError> {
    let shapes = std::mem::take(&mut geometry.shapes);
    let placements = std::mem::take(&mut geometry.placements);
    let pins = std::mem::take(&mut geometry.pins);
    // The refusal is returned, where `encode_to_vec` panics, so that the
    // drawing is put back on every path.
    let written = geometry.try_encode_to_vec();
    geometry.shapes = shapes;
    geometry.placements = placements;
    geometry.pins = pins;
    written
}

/// The library of the cells that `tree` made, sorted by name, as cell.proto
/// keeps a library's cells and cell.py's `_library_bytes` writes them, each
/// written back as it was read (`Tree::bytes`), with the library's top and
/// PDK: what a parent's cells file holds of a child's cells.
pub fn written_back(tree: &Tree) -> Vec<u8> {
    let mut order: Vec<usize> = (0..tree.cells().len()).collect();
    // A tree's names are unique; Rust's order of strs, their bytes', is
    // Python's, by code point.
    order.sort_unstable_by(|&a, &b| tree.name(a).cmp(tree.name(b)));
    let cells: Vec<Vec<u8>> = order.iter().map(|&at| tree.bytes(at).to_vec()).collect();
    let library = tree.library();
    cell_library::library(&cells, &library.top, &library.pdk)
}
