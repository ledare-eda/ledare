//! Writes the rows' declarations of a stick diagram in one variant of its
//! block (proposals/stick_blocks.md, step 1): reads the diagram, evaluates
//! its formulas in the variant, resolves it there with every check of
//! stick_format.md's "Each variant checks", and writes the declarations
//! that the rows' placement reads, a binary `ledare.rows.Declarations`
//! (rows/declarations.proto), and beside them the statements that the rows
//! draw by, which the caller states before it places them, a binary
//! `ledare.Statements` (statements.proto;
//! `stick_expansion::statements::rows_statements`). Where the diagram fails in the variant, or
//! the rows' crate refuses its declarations, prints each diagnostic at its
//! place and exits 1, writing nothing; exits 2 where its inputs don't read.
//!
//! A diagram with subcells, `def name():` (stick_format.md, "Subcells"), is
//! refused at each `def`: subcells aren't drawn yet, so their build stops
//! here, at its first action. `stick_check` and the other tools read and
//! check such a diagram whole.
//!
//! Usage:
//!
//! ```text
//! stick_declarations --diagram=<block>.stk --descriptors=<descriptor set>
//!     --message=<parameters message's full name> --pdks=gf180mcuD,sky130A
//!     --pdk-descriptors=<pdk.proto's descriptor set>
//!     --variant=<name>:<pdk>:<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb>
//!     --output=<declarations.binpb> --statements=<statements.binpb>
//! ```
//!
//! The variant's files are what its block's targets write, as
//! `stick_check` reads them.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use statements_rust_proto::ledare::Statements;
use stick_frontend::{
    DescriptorPool, Diagnostic, Document, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate,
    read, resolve, switches,
};

struct Args {
    diagram: String,
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: String,
    variant: [String; 6],
    output: String,
    statements: String,
}

fn args() -> Result<Args, String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        flags.insert(flag.to_string(), value.to_string());
    }
    let mut take = |flag: &str| {
        flags
            .remove(flag)
            .ok_or_else(|| format!("{flag} is required"))
    };
    let variant = take("--variant")?;
    let parts: Vec<String> = variant.split(':').map(String::from).collect();
    let Ok(variant) = <[String; 6]>::try_from(parts) else {
        return Err(format!(
            "--variant={variant}: not name:pdk:parameters:circuit:images:pdk_descriptor"
        ));
    };
    Ok(Args {
        diagram: take("--diagram")?,
        descriptors: take("--descriptors")?,
        message: take("--message")?,
        pdks: take("--pdks")?.split(',').map(Pdk::new).collect(),
        pdk_descriptors: take("--pdk-descriptors")?,
        variant,
        output: take("--output")?,
        statements: take("--statements")?,
    })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("stick_declarations: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args = args()?;
    let pool = Arc::new(
        DescriptorPool::decode(&read_file(&args.descriptors)?)
            .map_err(|e| format!("{}: {e}", args.descriptors))?,
    );
    let pdk_pool = Arc::new(
        DescriptorPool::decode(&read_file(&args.pdk_descriptors)?)
            .map_err(|e| format!("{}: {e}", args.pdk_descriptors))?,
    );
    let name = args.diagram.rsplit('/').next().unwrap_or(&args.diagram);
    let text = String::from_utf8(read_file(&args.diagram)?)
        .map_err(|e| format!("{}: {e}", args.diagram))?;
    let schema = Schema::new(&pool, &args.message, &args.pdks).map_err(|diagnostics| {
        diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let [variant, pdk, parameters, circuit, images, descriptor] = &args.variant;
    let mut values = DynamicMessage::new_by_name(pool.clone(), &args.message)
        .ok_or_else(|| format!("the descriptor set has no {}", args.message))?;
    values
        .merge(&read_file(parameters)?)
        .map_err(|e| format!("{parameters}: {e}"))?;
    let layers = PdkLayers::decode(&pdk_pool, &read_file(descriptor)?)
        .map_err(|e| format!("{descriptor}: {e}"))?;
    let facts = Facts::decode(&read_file(circuit)?, &read_file(images)?, layers)
        .map_err(|e| format!("{circuit}: {e}"))?;
    let label = format!("{variant} on {pdk}");
    let found = read(&text, &schema).and_then(|document| {
        if !document.subcells.is_empty() {
            return Err(not_drawn(&document));
        }
        let pdk = Pdk::new(pdk);
        let evaluated = evaluate(&document, &values, pdk.clone())?;
        let switches = switches(&document, &values, pdk);
        let resolved = resolve(&document, &switches, &evaluated, &facts)?;
        let declarations = stick_expansion::declarations(&resolved, name, &text)?;
        let statements = Statements {
            statements: stick_expansion::statements::rows_statements(&resolved),
            ..Default::default()
        };
        Ok((declarations, statements))
    });
    match found {
        Ok((declarations, statements)) => {
            std::fs::write(&args.output, declarations.encode_to_vec())
                .map_err(|e| format!("{}: {e}", args.output))?;
            std::fs::write(&args.statements, statements.encode_to_vec())
                .map_err(|e| format!("{}: {e}", args.statements))?;
            Ok(true)
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                let diagnostic: Diagnostic = diagnostic.in_variant(&label);
                print!("{}", diagnostic.render(name, &text));
            }
            Ok(false)
        }
    }
}

/// Why a diagram with subcells isn't drawn: a diagnostic at each `def`.
fn not_drawn(document: &Document) -> Vec<Diagnostic> {
    document
        .subcells
        .iter()
        .map(|subcell| {
            Diagnostic::new(
                subcell.name.range,
                format!(
                    "the subcell `{}`: subcells aren't drawn yet, so a block's build stops at \
                     a diagram that has one; `stick_check` reads and checks it",
                    subcell.name.value
                ),
            )
        })
        .collect()
}
