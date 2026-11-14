//! What the expansion's tests share: the rows of a diagram's variant placed
//! by the rows' crate, as the layout places step 1's declarations
//! (proposals/stick_blocks.md, "Where the tests go").

use buffa::MessageField;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::{Declarations, PlaceRequest, place_result};

/// The rows that `declarations` declare, placed by the rows' crate on
/// `pdk`'s rules for the top module of `circuit`, with none of the
/// statements that the rows draw by; or the placement's problems, in
/// words.
pub fn placed(declarations: Declarations, circuit: &Package, pdk: &Pdk) -> Result<Rows, String> {
    let module = circuit
        .modules
        .iter()
        .find(|m| m.name == circuit.top)
        .ok_or_else(|| format!("the circuit has no module {:?}", circuit.top))?;
    let request = PlaceRequest {
        rules: MessageField::some(pdk.clone()),
        declarations: MessageField::some(declarations),
        circuit: MessageField::some(module.clone()),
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
