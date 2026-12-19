// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec check's bench and spec read and checked, as `plan` and `report`
//! read them: against the descriptors of the block's messages and the
//! condition's, the types' descriptions and the ports of the block under
//! test (`spec_format::check`); and the block's messages decoded by those
//! descriptors and the types'.

use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use std::collections::BTreeMap;

use circuit_rust_proto::ledare::{Package, Port, device, module};
use spec_format::model::{Bench, Spec};
use spec_format::{
    Diagnostic, File, FileDescriptorSet, Formulas, MeasurementType, PortKinds, Schema, TypedLimits,
    check_typed, read_bench, read_spec,
};

use crate::BlockUnderTest;
use crate::scope::Messages;

/// The condition's message, which a bench's and a spec's expressions read
/// (`condition().vdd`).
const CONDITION: &str = "ledare.Condition";

/// A file's path, as an error names it, and its text.
#[derive(Clone, Copy)]
pub struct Text<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

/// What a check reads of its block beside its bench and its spec: what its
/// Python wrote of it, the descriptors of its messages and the condition's,
/// their full names, and its types.
pub struct Block {
    pub block: BlockUnderTest,
    pub descriptors: FileDescriptorSet,
    pub parameters_type: String,
    pub requirements_type: String,
    pub types: Vec<MeasurementType>,
}

/// A check's bench and spec, checked, each file's formulas converted or
/// expanded, with what it reads of its block, its messages decoded by the
/// descriptors of the block's and the types', which `pool` holds, and the
/// schema that they were checked against, which a look's check reads too
/// (ledare/spec/look).
pub struct Loaded {
    pub bench: Bench,
    pub spec: Spec,
    pub bench_file: String,
    pub spec_file: String,
    pub bench_formulas: Formulas,
    pub spec_formulas: Formulas,
    pub block: BlockUnderTest,
    pub types: Vec<MeasurementType>,
    pub pool: Arc<DescriptorPool>,
    pub messages: Messages,
    /// The unit that the checker types each expectation's limit in.
    pub typed: TypedLimits,
    pub schema: Schema,
}

/// Every diagnostic, rendered as a reader of `bench` and `spec` finds it.
fn rendered(diagnostics: &[Diagnostic], bench: Text, spec: Text) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| match diagnostic.file {
            File::Bench => diagnostic.render(bench.path, bench.text),
            File::Spec => diagnostic.render(spec.path, spec.text),
            // A check of a bench and a spec reads no look.
            File::Look => diagnostic.render("look", ""),
        })
        .collect()
}

/// `bench` and `spec` read and checked against `block`, or every reason
/// that they don't check, each at its place in its file.
pub fn loaded(bench: Text, spec: Text, block: Block) -> Result<Loaded, Vec<String>> {
    let one = |why: String| vec![why];
    let (read, specified) = match (read_bench(bench.text), read_spec(spec.text)) {
        (Ok(read), Ok(specified)) => (read, specified),
        (read, specified) => {
            let mut all = Vec::new();
            for errors in [read.err(), specified.err()].into_iter().flatten() {
                all.extend(rendered(&errors, bench, spec));
            }
            return Err(all);
        }
    };
    let package = block
        .block
        .dut
        .as_option()
        .and_then(|dut| dut.testbench.as_option())
        .ok_or_else(|| one("the block under test has no circuit".to_string()))?;
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top);
    let ports: Vec<String> = top
        .map(|top| top.ports.iter().map(|port| port.name.clone()).collect())
        .unwrap_or_default();
    let schema = Schema::new(
        block.descriptors.clone(),
        &block.parameters_type,
        &block.requirements_type,
        CONDITION,
        block.types.clone(),
        &ports,
    )
    .map_err(one)?
    .with_port_kinds(
        top.into_iter()
            .flat_map(|top| top.ports.iter().map(port_kind)),
    )
    .with_port_groups(top.into_iter().flat_map(|top| {
        circuit::port_groups::groups(top).into_iter().map(|group| {
            (
                group.name.to_string(),
                group.ports.iter().map(|p| p.name.clone()).collect(),
            )
        })
    }));
    // An extracted block's SPICE text places no children that a schema
    // can name: a driver of a child of it the checker leaves to the
    // runner, as its activities are its schematic's.
    let schema = match children(package) {
        Some(found) => schema.with_children(found),
        None => schema,
    };
    // The source schematic's MOSFETs, before and after layout alike, which
    // `schematic()` reads.
    let mosfets = block.block.schematic.as_option().map(mosfets);
    let schema = match &mosfets {
        Some(found) => schema.with_mosfets(found.keys().cloned()),
        None => schema,
    };
    let (diagnostics, typed) = check_typed(&read, &specified, &schema);
    if !diagnostics.is_empty() {
        return Err(rendered(&diagnostics, bench, spec));
    }
    let mut pool = DescriptorPool::new(block.descriptors)
        .map_err(|error| one(format!("the block's descriptors: {error}")))?;
    for found in &block.types {
        pool.add_file_descriptor_set(found.descriptors.clone())
            .map_err(|error| one(format!("{}'s descriptors: {error}", found.name)))?;
    }
    let pool = Arc::new(pool);
    let messages = Messages::decode(
        pool.clone(),
        &block.parameters_type,
        &block.block.parameters,
        &block.requirements_type,
        &block.block.requirements,
    )
    .map_err(one)?;
    let messages = match mosfets {
        Some(found) => messages.with_mosfets(found),
        None => messages,
    };
    let bench_formulas = Formulas::of(&read.formulas, bench.path).map_err(one)?;
    let spec_formulas = Formulas::of(&specified.formulas, spec.path).map_err(one)?;
    Ok(Loaded {
        bench_formulas,
        spec_formulas,
        bench: read,
        spec: specified,
        bench_file: bench.path.to_string(),
        spec_file: spec.path.to_string(),
        block: block.block,
        types: block.types,
        pool,
        messages,
        typed,
        schema,
    })
}

/// The MOSFETs of `package`'s top module, a block's source schematic's,
/// each its multiplier by its device's name (`schematic()`).
pub fn mosfets(package: &Package) -> BTreeMap<String, i32> {
    let top = package
        .modules
        .iter()
        .find(|found| found.name == package.top);
    let Some(module::Body::Netlist(netlist)) = top.and_then(|top| top.body.as_ref()) else {
        return BTreeMap::new();
    };
    netlist
        .devices
        .iter()
        .filter_map(|found| match &found.kind {
            Some(device::Kind::Mosfet(mosfet)) => Some((found.name.clone(), mosfet.multiplier)),
            _ => None,
        })
        .collect()
}

/// `port`'s name, direction and role, by circuit.proto's names, `INPUT`
/// and `SIGNAL`, as a schema carries them (`Schema::with_port_kinds`): the
/// format's conversion, which a picture holds a driver's gate to too
/// (`spec_format::circuit_port_kind`).
pub fn port_kind(port: &Port) -> (String, String, String) {
    spec_format::circuit_port_kind(port)
}

/// The children of `package`'s top module, the instances that it places,
/// each by its name with its module's ports, each a port's name, direction
/// and role (`port_kind`), as a schema carries them
/// (`Schema::with_children`); none of a module of cards, an extracted
/// block's, which names none.
pub fn children(package: &Package) -> Option<Vec<(String, PortKinds)>> {
    let module = |name: &str| package.modules.iter().find(|found| found.name == name);
    let top = module(&package.top)?;
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        return None;
    };
    let found = netlist
        .instances
        .iter()
        .map(|instance| {
            let ports = module(&instance.module)
                .map(|found| found.ports.iter().map(port_kind).collect())
                .unwrap_or_default();
            (instance.name.clone(), ports)
        })
        .collect();
    Some(found)
}
