// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the expansion's tests share: the rows of a diagram's variant placed
//! by the rows' crate, as the layout places step 1's declarations
//! (proposals/done/stick_blocks.md, "Where the tests go"), with the children's
//! cells that its rows of cells place, as `place_rows` takes them.

use buffa::MessageField;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::{Declarations, PlaceRequest, place_result};

/// The rows that `declarations` declare, placed by the rows' crate on
/// `pdk`'s rules for the top module of `circuit`, with none of the
/// statements that the rows draw by, its rows of cells placing the cells
/// of `cells`, the children's, each as a Library of its own whose top it
/// is ([`alone`]), and the modules of `circuit` that its instances name, as
/// `place_rows` gives them (`PlaceRequest.cells`, `modules`); or the
/// placement's problems, in words.
pub fn placed(
    declarations: Declarations,
    circuit: &Package,
    pdk: &Pdk,
    cells: &Library,
) -> Result<Rows, String> {
    let module = circuit
        .modules
        .iter()
        .find(|m| m.name == circuit.top)
        .ok_or_else(|| format!("the circuit has no module {:?}", circuit.top))?;
    let request = PlaceRequest {
        rules: MessageField::some(pdk.clone()),
        declarations: MessageField::some(declarations),
        circuit: MessageField::some(module.clone()),
        cells: alone(cells),
        modules: rows_inputs::modules(circuit, module),
        ..Default::default()
    };
    match rows::messages::place(&request).result {
        Some(place_result::Result::Placed(placed)) => {
            Ok(placed.rows.as_option().cloned().unwrap_or_default())
        }
        Some(place_result::Result::Problems(problems)) => Err(format!("{problems:?}")),
        None => Err("the placement gives no result".to_string()),
    }
}

/// Each cell of `library` as a Library of its own, its top that cell, on
/// `library`'s PDK, as each child's own target writes its cells.
pub fn alone(library: &Library) -> Vec<Library> {
    library
        .cells
        .iter()
        .map(|cell| Library {
            top: cell.name.clone(),
            pdk: library.pdk.clone(),
            cells: vec![cell.clone()],
            ..Default::default()
        })
        .collect()
}
