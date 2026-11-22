//! What the crate's tests share: the fixtures' inputs, the parameters of
//! fixtures/parameters.txtpb, the circuit of circuits/gf180mcuD.txtpb and
//! gf180mcuD's descriptor, and a script's outcome with them, as the
//! fixtures' golden file holds one; and those of the fixtures of rows of
//! cells, the rows' fixtures' DAC on sky130A with its children's cells and
//! fixtures/cells.txtpb's parameters.

use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk;

use crate::{Inputs, describe, run};

/// The name that the tests' scripts are given.
pub(crate) const NAME: &str = "test.stk.star";

/// The bytes of the runfile that the environment variable `variable` names.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is in the runfiles"));
    std::fs::read(file).expect("a runfile")
}

/// The fixtures' parameters of the file that the environment variable
/// `variable` names.
fn parameters_of(variable: &str) -> DynamicMessage {
    let pool = DescriptorPool::decode(&runfile("PROCEDURAL_LAYOUT_TEST_DESCRIPTORS"))
        .expect("a descriptor set");
    let mut message = DynamicMessage::new_by_name(
        Arc::new(pool),
        "ledare.procedural_layout_test.LayoutTestParameters",
    )
    .expect("the fixtures' message");
    message
        .merge(&runfile(variable))
        .expect("the fixtures' parameters");
    message
}

/// The fixtures' parameters.
pub(crate) fn parameters() -> DynamicMessage {
    parameters_of("PARAMETERS")
}

/// The fixtures' circuit on gf180mcuD.
pub(crate) fn package() -> Package {
    Package::decode_from_slice(&runfile("CIRCUIT")).expect("a package")
}

/// gf180mcuD's descriptor.
pub(crate) fn pdk() -> Pdk {
    Pdk::decode_from_slice(&runfile("GF180MCUD")).expect("a descriptor")
}

/// The inputs of `text` with the fixtures' parameters, circuit and PDK.
pub(crate) fn inputs(text: &str) -> Inputs {
    Inputs::new(NAME, text.to_string(), parameters(), package(), pdk()).expect("the inputs")
}

/// What `text` gives with the fixtures' inputs: its outputs as `describe`
/// writes them, or each error rendered at its place.
pub(crate) fn outcome(text: &str) -> String {
    match run(&inputs(text)) {
        Ok(outputs) => describe(&outputs, NAME, text),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(NAME, text))
            .collect(),
    }
}

/// The inputs of `text` with the fixtures of rows of cells' parameters, the
/// DAC's circuit, sky130A's descriptor and the DAC's children's cells.
pub(crate) fn dac_inputs(text: &str) -> Inputs {
    let cells = ["LATCH", "HALF"]
        .iter()
        .map(|variable| Library::decode_from_slice(&runfile(variable)).expect("a child's cells"))
        .collect();
    Inputs::new(
        NAME,
        text.to_string(),
        parameters_of("CELLS_PARAMETERS"),
        Package::decode_from_slice(&runfile("DAC")).expect("a package"),
        Pdk::decode_from_slice(&runfile("SKY130A")).expect("a descriptor"),
    )
    .expect("the inputs")
    .with_cells(cells)
}

/// What `text` gives with the DAC's inputs (`dac_inputs`), as `outcome`
/// gives it.
pub(crate) fn dac_outcome(text: &str) -> String {
    match run(&dac_inputs(text)) {
        Ok(outputs) => describe(&outputs, NAME, text),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(NAME, text))
            .collect(),
    }
}

/// The script whose program, `layout()`, is `body`, its lines indented
/// under the function's: its words run there, as none but the reading
/// words run at the top level.
pub(crate) fn program(body: &str) -> String {
    let mut text = String::from("def layout():\n");
    for line in body.lines() {
        text.push_str("    ");
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// The script whose top level is `body`, its program, `layout()`, doing
/// nothing: what the reading words read there.
pub(crate) fn top_level(body: &str) -> String {
    format!("{body}\ndef layout():\n    pass\n")
}

/// The first line of what `text` gives: an error's place and message.
pub(crate) fn error(text: &str) -> String {
    outcome(text).lines().next().unwrap_or_default().to_string()
}

/// The rows that every test that places rows places: the loads, the pair
/// and the tail between a rail of each supply.
pub(crate) const ROWS: &str = "[rail(\"top\", \"vdd\"), row(\"loads\", \"M3 M4\", sd = \"down\"), \
     row(\"pair\", \"M1 M2\", sd = \"up\"), row(\"tail\", \"M0\", sd = \"up\"), \
     rail(\"ground\", \"vss\")]";
