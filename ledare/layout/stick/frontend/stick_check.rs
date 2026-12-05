// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checks a stick diagram in every declared variant of its block, on each of
//! its PDKs (proposals/done/stick.md, step 4): evaluates its formulas there and
//! resolves it, with every check of stick_format.md's "Each variant checks".
//! Prints each diagnostic at its place, with the variants that it holds in,
//! merged across them, and then the points that the symmetry statements that
//! compare them give no image, which aren't failures. Exits 1 where a
//! variant fails, 2 where its inputs don't read.
//!
//! Usage:
//!
//! ```text
//! stick_check --diagram=<block>.stk --descriptors=<descriptor set>
//!     --message=<parameters message's full name> --pdks=gf180mcuD,sky130A
//!     --pdk-descriptors=<pdk.proto's descriptor set>
//!     --variant=<name>:<pdk>:<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb>
//!     ... [--part=<part.binpb> [--callee=<part.binpb> ...] | --subcells=<directory>]
//! ```
//!
//! A variant's files are what its block's targets write:
//! `name_<pdk>_parameters.binpb`, `name_<pdk>_schematic_circuit.binpb`,
//! `name_<pdk>_net_images.binpb`, and the PDK's compiled descriptor.
//!
//! A diagram with subcells is checked whole, its call tree among it, at
//! the file's own lines (stick_format.md, "Subcells"). A scope's derived
//! source, which `stick_declarations` writes in one variant, is checked in
//! that variant alone, its one `--variant`: with `--part=<part.binpb>`, as
//! that subcell's, its diagnostics naming the subcell, and a
//! `--callee=<part.binpb>` for each subcell that it calls, of the level
//! below its own, as `stick_declarations` writes them
//! (`level_<k>/<def>/part.binpb`), each that its part names and no other;
//! with `--subcells=<dir>`, `stick_declarations`' directory, as the block's
//! own layout's, which calls the subcells whose parts it holds
//! (`stick_frontend::Part::of_level`).

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Part, Pdk, PdkLayers, Schema, Scope, VariantFacts,
    check_derived, check_variants, read,
};

struct Args {
    diagram: String,
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: String,
    variants: Vec<[String; 6]>,
    /// The part of the subcell whose derived source the diagram is, if it
    /// is one.
    part: Option<String>,
    /// The directory of the subcells that the diagram, the block's own
    /// layout's derived source, calls, if it is one.
    subcells: Option<String>,
    /// The parts of the subcells that the subcell of `part` calls, a
    /// `--callee` each.
    callees: Vec<String>,
}

fn args() -> Result<Args, String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut variants = Vec::new();
    let mut callees = Vec::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == "--callee" {
            callees.push(value.to_string());
        } else if flag == "--variant" {
            let parts: Vec<String> = value.split(':').map(String::from).collect();
            let Ok(parts) = <[String; 6]>::try_from(parts) else {
                return Err(format!(
                    "{arg}: not --variant=name:pdk:parameters:circuit:images:pdk_descriptor"
                ));
            };
            variants.push(parts);
        } else {
            flags.insert(flag.to_string(), value.to_string());
        }
    }
    let part = flags.remove("--part");
    let subcells = flags.remove("--subcells");
    if (part.is_some() || subcells.is_some()) && variants.len() != 1 {
        return Err(
            "--part and --subcells check a derived source in the one variant that it was \
             written in: give one --variant"
                .to_string(),
        );
    }
    if part.is_some() && subcells.is_some() {
        return Err(
            "--part and --subcells: a derived source is a subcell's or the block's own layout's"
                .to_string(),
        );
    }
    if part.is_none() && !callees.is_empty() {
        return Err(
            "--callee without --part: a callee's part is given to the subcell that calls it"
                .to_string(),
        );
    }
    let mut take = |flag: &str| {
        flags
            .remove(flag)
            .ok_or_else(|| format!("{flag} is required"))
    };
    Ok(Args {
        diagram: take("--diagram")?,
        descriptors: take("--descriptors")?,
        message: take("--message")?,
        pdks: take("--pdks")?.split(',').map(Pdk::new).collect(),
        pdk_descriptors: take("--pdk-descriptors")?,
        variants,
        part,
        subcells,
        callees,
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
            eprintln!("stick_check: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args = args()?;
    let pool = Arc::new(
        DescriptorPool::decode_with_options(
            &read_file(&args.descriptors)?,
            &build_decode::options(),
        )
        .map_err(|e| format!("{}: {e}", args.descriptors))?,
    );
    let pdk_pool = Arc::new(
        DescriptorPool::decode_with_options(
            &read_file(&args.pdk_descriptors)?,
            &build_decode::options(),
        )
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
    let part = match &args.part {
        Some(path) => Some(Part::decode(&read_file(path)?).map_err(|e| format!("{path}: {e}"))?),
        None => None,
    };
    let callees = match &args.subcells {
        Some(directory) => Some(Part::of_level(directory)?),
        None => None,
    };
    let called: Vec<Part> = args
        .callees
        .iter()
        .map(|path| Part::read(path))
        .collect::<Result<_, _>>()?;
    if let Some(part) = &part {
        part.callees_given(&called)?;
    }
    let scope = match (&part, &callees) {
        (Some(part), _) => Some(Scope::Subcell(part, &called)),
        (None, Some(callees)) => Some(Scope::Block(callees)),
        (None, None) => None,
    };
    // A subcell's derived source is named after it in its diagnostics.
    let name = part.as_ref().map_or(name, |p| p.name.as_str());
    let document = match scope {
        Some(_) => None,
        None => match read(&text, &schema) {
            Ok(document) => Some(document),
            Err(diagnostics) => {
                for diagnostic in diagnostics {
                    print!("{}", diagnostic.render(name, &text));
                }
                return Ok(false);
            }
        },
    };
    let mut inputs = Vec::new();
    for [variant, pdk, parameters, circuit, images, descriptor] in &args.variants {
        let mut message = DynamicMessage::new_by_name(pool.clone(), &args.message)
            .ok_or_else(|| format!("the descriptor set has no {}", args.message))?;
        message
            .merge_with_options(&read_file(parameters)?, &build_decode::options())
            .map_err(|e| format!("{parameters}: {e}"))?;
        let layers = PdkLayers::decode(&pdk_pool, &read_file(descriptor)?)
            .map_err(|e| format!("{descriptor}: {e}"))?;
        let facts = Facts::decode(&read_file(circuit)?, &read_file(images)?, layers)
            .map_err(|e| format!("{circuit}: {e}"))?;
        inputs.push((format!("{variant} on {pdk}"), message, Pdk::new(pdk), facts));
    }
    let variants: Vec<VariantFacts> = inputs
        .iter()
        .map(|(name, parameters, pdk, facts)| VariantFacts {
            name: name.clone(),
            parameters,
            pdk: pdk.clone(),
            facts,
        })
        .collect();
    let report = match (&document, scope) {
        (Some(document), _) => check_variants(&text, document, &variants),
        (None, Some(scope)) => check_derived(&text, &schema, &variants[0], scope),
        (None, None) => unreachable!("a document read where no scope is given"),
    };
    for diagnostic in &report.diagnostics {
        print!("{}", diagnostic.render(name, &text));
    }
    if !report.unpaired.is_empty() {
        println!(
            "What the symmetry statements list: the points that none gives an image and the free ends that none places:"
        );
        for point in &report.unpaired {
            print!("{}", point.render(name, &text));
        }
    }
    println!(
        "{name}: {} of {} variants pass",
        report.passed.len(),
        variants.len()
    );
    Ok(report.diagnostics.is_empty())
}
