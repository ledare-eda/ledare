//! A spec check's bench and spec read and checked, as `plan` and `report`
//! read them: against the descriptors of the block's messages and the
//! condition's, the types' descriptions and the ports of the block under
//! test (`spec_format::check`); and the block's messages decoded by those
//! descriptors and the types'.

use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use circuit_rust_proto::ledare::Port;
use spec_format::model::{Bench, Spec};
use spec_format::{
    Diagnostic, File, FileDescriptorSet, Formulas, MeasurementType, Schema, check, read_bench,
    read_spec,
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
/// expanded, with what it reads of its block, and its messages decoded by
/// the descriptors of the block's and the types', which `pool` holds.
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
}

/// Every diagnostic, rendered as a reader of `bench` and `spec` finds it.
fn rendered(diagnostics: &[Diagnostic], bench: Text, spec: Text) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| match diagnostic.file {
            File::Bench => diagnostic.render(bench.path, bench.text),
            File::Spec => diagnostic.render(spec.path, spec.text),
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
    );
    let diagnostics = check(&read, &specified, &schema);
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
    })
}

/// `port`'s name, direction and role, by circuit.proto's names, `INPUT`
/// and `SIGNAL`, as a schema carries them (`Schema::with_port_kinds`).
pub fn port_kind(port: &Port) -> (String, String, String) {
    let name = |known: Option<String>| known.unwrap_or_else(|| "UNKNOWN".to_string());
    (
        port.name.clone(),
        name(port.direction.as_known().map(|found| format!("{found:?}"))),
        name(port.role.as_known().map(|found| format!("{found:?}"))),
    )
}
