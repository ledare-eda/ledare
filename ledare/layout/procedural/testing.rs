// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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

/// The rows-of-cells fixtures' parameters (with no transistor/bias statements).
pub(crate) fn cells_parameters() -> DynamicMessage {
    parameters_of("CELLS_PARAMETERS")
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
    Inputs::new(NAME, text.to_string(), parameters(), package(), pdk())
        .expect("the inputs")
        .without_port_pin_check()
}

/// What `text` gives with the fixtures' inputs: its outputs as `describe`
/// writes them, or each error rendered at its place.
pub(crate) fn outcome(text: &str) -> String {
    rendered(text, &inputs(text))
}

/// The inputs of `text` with the fixtures of rows of cells' parameters,
/// `package`, the DAC's circuit or one made from it, sky130A's descriptor
/// and the DAC's children's cells.
pub(crate) fn dac_inputs_of(text: &str, package: Package) -> Inputs {
    let cells = ["LATCH", "HALF"]
        .iter()
        .map(|variable| Library::decode_from_slice(&runfile(variable)).expect("a child's cells"))
        .collect();
    Inputs::new(
        NAME,
        text.to_string(),
        parameters_of("CELLS_PARAMETERS"),
        package,
        Pdk::decode_from_slice(&runfile("SKY130A")).expect("a descriptor"),
    )
    .expect("the inputs")
    .with_cells(cells)
    .without_port_pin_check()
}

/// The DAC's circuit.
pub(crate) fn dac() -> Package {
    Package::decode_from_slice(&runfile("DAC")).expect("a package")
}

/// The inputs of `text` with the fixtures of rows of cells' parameters, the
/// DAC's circuit, sky130A's descriptor and the DAC's children's cells.
pub(crate) fn dac_inputs(text: &str) -> Inputs {
    dac_inputs_of(text, dac())
}

/// What `text` gives with the DAC's inputs (`dac_inputs`), as `outcome`
/// gives it.
pub(crate) fn dac_outcome(text: &str) -> String {
    rendered(text, &dac_inputs(text))
}

/// The DAC's inputs (`dac_inputs`) of `text`, its comparator's latch, XC,
/// given two matched groups that a statement names by their members' paths,
/// "XC/M1": M1, M2 and a resistor R1, which asks for no unrelated
/// conductors and for the same metal, and two MOSFETs M4 and M5, which asks
/// for the same metal. The latch's cell
/// draws no channel, so no rows of cells may place XC, whose records would
/// find none; a statement's check against the schematic's groups needs no
/// rows.
pub(crate) fn matched_dac_inputs(text: &str) -> Inputs {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{
        Device, Intent, MatchGroup, device, intent, match_group, module,
    };
    let mut package = dac();
    let latch = (package.modules.iter_mut())
        .find(|m| m.name == "latch")
        .expect("the DAC's latch");
    let Some(module::Body::Netlist(netlist)) = &mut latch.body else {
        panic!("the latch's netlist");
    };
    netlist.devices.push(Device {
        name: "R1".into(),
        kind: Some(device::Kind::PdkResistor(Box::default())),
        ..Default::default()
    });
    for name in ["M4", "M5"] {
        let mut mosfet = netlist.devices[0].clone();
        mosfet.name = name.into();
        netlist.devices.push(mosfet);
    }
    let group = |members: &[&str], geometry: &[match_group::Geometry]| Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: geometry.iter().map(|g| EnumValue::from(*g)).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    netlist.intents.push(group(
        &["M1", "M2", "R1"],
        &[
            match_group::Geometry::NO_UNRELATED_CONDUCTORS,
            match_group::Geometry::EQUAL_METAL_COVERAGE,
        ],
    ));
    netlist.intents.push(group(
        &["M4", "M5"],
        &[match_group::Geometry::EQUAL_METAL_COVERAGE],
    ));
    dac_inputs_of(text, package)
}

/// What `text` gives with the DAC's inputs, its latch's group among them
/// (`matched_dac_inputs`), as `outcome` gives it.
pub(crate) fn matched_dac_outcome(text: &str) -> String {
    rendered(text, &matched_dac_inputs(text))
}

/// The inputs of `text` with the fixtures' inputs, their circuit given
/// capacitors of units on gf180mcuD's MIM: CU and CV, 5 um square, two
/// units each, from bias to inp and to inn, a matched group that asks for
/// a common centroid, and CL, 5 um wide and 8 um long, two units, from bias
/// to tail.
pub(crate) fn units_inputs(text: &str) -> Inputs {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{
        Device, Intent, MatchGroup, PdkCapacitor, device, intent, match_group, module,
    };
    let mut package = package();
    let fixture = (package.modules.iter_mut())
        .find(|m| m.name == "fixture")
        .expect("the fixture's module");
    let Some(module::Body::Netlist(netlist)) = &mut fixture.body else {
        panic!("the fixture's netlist");
    };
    for (name, b, length) in [
        ("CU", "inp", 5000),
        ("CV", "inn", 5000),
        ("CL", "tail", 8000),
    ] {
        netlist.devices.push(Device {
            name: name.into(),
            kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: "bias".into(),
                b: b.into(),
                cell: "cap_mim_2f0fF".into(),
                device_class: "mim".into(),
                width_nm: 5000,
                length_nm: length,
                multiplier: 2,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: vec!["CU".into(), "CV".into()],
            geometry: vec![EnumValue::from(match_group::Geometry::COMMON_CENTROID)],
            ..Default::default()
        }))),
        ..Default::default()
    });
    Inputs::new(NAME, text.to_string(), parameters(), package, pdk())
        .expect("the inputs")
        .without_port_pin_check()
}

/// What `text` gives with the inputs of capacitors of units
/// (`units_inputs`), as `outcome` gives it.
pub(crate) fn units_outcome(text: &str) -> String {
    rendered(text, &units_inputs(text))
}

/// The fixtures' inputs extended with a second diff-pair and diode-load
/// quartet (`M5`, `M6` PMOS on `outn2`/`outp2`; `M7`, `M8` NMOS on
/// `outn2`/`outp2`), so a 4-row script can place two opposing-join pairs
/// for `mirror_x`, `mirror_y`, and `half_turn` image tests.
pub(crate) fn two_pair_inputs(text: &str) -> Inputs {
    use circuit_rust_proto::ledare::{device, module};
    let mut package = package();
    let fixture = (package.modules.iter_mut())
        .find(|m| m.name == "fixture")
        .expect("the fixture's module");
    let Some(module::Body::Netlist(netlist)) = &mut fixture.body else {
        panic!("the fixture's netlist");
    };
    netlist.nets.push("outn2".into());
    netlist.nets.push("outp2".into());
    let mut extra = Vec::new();
    for (src, dst, drain, gate) in [
        ("M3", "M5", "outn2", "outn2"),
        ("M4", "M6", "outp2", "outp2"),
        ("M1", "M7", "outn2", "inp"),
        ("M2", "M8", "outp2", "inn"),
    ] {
        let mut dev = netlist
            .devices
            .iter()
            .find(|d| d.name == src)
            .expect("source MOSFET")
            .clone();
        dev.name = dst.into();
        let Some(device::Kind::Mosfet(m)) = &mut dev.kind else {
            panic!("{src} is a MOSFET");
        };
        m.d = drain.into();
        m.g = gate.into();
        extra.push(dev);
    }
    netlist.devices.extend(extra);
    Inputs::new(NAME, text.to_string(), parameters(), package, pdk())
        .expect("the inputs")
        .without_port_pin_check()
}

/// What `text` gives with `inputs`, as `outcome` gives it.
pub(crate) fn rendered(text: &str, inputs: &Inputs) -> String {
    match run(inputs) {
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

/// The rows that every test that places rows places, each bound to its name
/// on the one line: the loads, the pair and the tail between a rail of each
/// supply.
pub(crate) const BOUND: &str = "top = rail(\"top\", net(\"vdd\")); \
     loads = row(\"loads\", \"M3 M4\", sd = \"down\"); \
     pair = row(\"pair\", \"M1 M2\", sd = \"up\"); \
     tail = row(\"tail\", \"M0\", sd = \"up\"); \
     ground = rail(\"ground\", net(\"vss\"))";

/// `BOUND`'s rows as `place_rows` takes them.
pub(crate) const ROWS: &str = "[top, loads, pair, tail, ground]";
