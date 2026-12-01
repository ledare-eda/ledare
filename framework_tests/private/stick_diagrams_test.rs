// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reads each of the stick diagrams in stick/ with its block's schema, holds
//! that it prints back to itself byte for byte, and checks it in each
//! declared variant of its block, on each of the block's PDKs, as
//! `stick_check` does: every formula evaluates and every check of
//! stick_format.md's "Each variant checks" passes, but in the variants that
//! `--fails` names, where the test holds that the diagram fails with that
//! diagnostic alone. It pins the points that each diagram's symmetry
//! statements leave without an image, merged across the variants, to the
//! diagram's golden file, `stick/<block>_unpaired.commented.txt`, as a block's picture
//! test pins `Expansion.asymmetric`.
//!
//! Its arguments:
//!
//! - `diagram:descriptors:message:pdk,pdk`: the diagram's and the descriptor
//!   set's rlocation paths, the full name of the block's parameters message,
//!   and its PDKs;
//! - `--pdk-descriptors=path`: pdk.proto's descriptor set;
//! - `--variant=block:variant:pdk:parameters:circuit:images:pdk_descriptor`:
//!   a variant of the block whose diagram is `<block>.stk`, by its target's
//!   name, on a PDK, and the rlocation paths of its parameters in binary,
//!   its circuit from its schematic, its nets' images and the PDK's
//!   descriptor;
//! - `--fails=variant:pdk:message`: a variant in which the diagram fails,
//!   with the one diagnostic whose message is `message`;
//! - `--unpaired=block:path`: the block's golden file of unpaired points;
//! - `--update`, under `bazel run`: writes the golden files into the source
//!   tree.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, Diagnostic, DynamicMessage, Facts, Pdk, PdkLayers, Schema, VariantFacts,
    check_variants, print, read, switches,
};

struct Variant {
    block: String,
    name: String,
    pdk: String,
    /// The rlocation paths of its parameters, circuit, nets' images and PDK
    /// descriptor.
    files: [String; 4],
}

struct Inputs {
    runfiles: runfiles::Runfiles,
    pdk_pool: Arc<DescriptorPool>,
    variants: Vec<Variant>,
    fails: BTreeMap<(String, String), String>,
    goldens: BTreeMap<String, String>,
    update: bool,
}

impl Inputs {
    fn path(&self, rlocation: &str) -> Result<std::path::PathBuf, String> {
        self.runfiles
            .rlocation(rlocation)
            .ok_or_else(|| format!("{rlocation} is not in the runfiles\n"))
    }

    fn bytes(&self, rlocation: &str) -> Result<Vec<u8>, String> {
        std::fs::read(self.path(rlocation)?).map_err(|e| format!("{rlocation}: {e}\n"))
    }
}

/// Reads `arg`'s diagram, and checks it in each of the variants that are
/// its block's. What it prints, and whether it passes.
fn check(inputs: &Inputs, arg: &str) -> (String, bool) {
    let [diagram, descriptors, message, pdks] = arg.split(':').collect::<Vec<_>>()[..] else {
        return (
            format!("{arg}: not diagram:descriptors:message:pdks\n"),
            false,
        );
    };
    let name = diagram.rsplit('/').next().unwrap_or(diagram);
    let block = name.trim_end_matches(".stk");
    let read_diagram = || -> Result<_, String> {
        let pool = Arc::new(
            DescriptorPool::decode(&inputs.bytes(descriptors)?)
                .map_err(|e| format!("{descriptors}: {e}\n"))?,
        );
        let pdks: Vec<Pdk> = pdks.split(',').map(Pdk::new).collect();
        let render = |text: &str, diagnostics: Vec<Diagnostic>| {
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.render(name, text))
                .collect::<String>()
        };
        let schema = Schema::new(&pool, message, &pdks).map_err(|d| render("", d))?;
        let text =
            String::from_utf8(inputs.bytes(diagram)?).map_err(|e| format!("{diagram}: {e}\n"))?;
        let document = read(&text, &schema).map_err(|d| render(&text, d))?;
        let printed = print(&document);
        if printed != text {
            let line = text
                .lines()
                .zip(printed.lines())
                .position(|(a, b)| a != b)
                .map_or(text.lines().count().min(printed.lines().count()), |i| i)
                + 1;
            return Err(format!(
                "{name} reads, but doesn't print back to itself: first at its line \
                 {line}\n{printed}"
            ));
        }
        Ok((pool, text, document))
    };
    let (pool, text, document) = match read_diagram() {
        Ok(read) => read,
        Err(error) => return (error, false),
    };
    let mut out = format!("{name}: reads, and prints back to itself\n");
    let mut passed = true;
    let mut unpaired = Vec::new();
    for variant in inputs.variants.iter().filter(|v| v.block == block) {
        let label = format!("{} on {}", variant.name, variant.pdk);
        let decoded = || -> Result<(DynamicMessage, Facts), String> {
            let [parameters, circuit, images, descriptor] = &variant.files;
            let mut values = DynamicMessage::new_by_name(pool.clone(), message)
                .ok_or_else(|| format!("the descriptor set has no {message}\n"))?;
            values
                .merge(&inputs.bytes(parameters)?)
                .map_err(|e| format!("{parameters}: {e}\n"))?;
            let layers = PdkLayers::decode(&inputs.pdk_pool, &inputs.bytes(descriptor)?)
                .map_err(|e| format!("{descriptor}: {e}\n"))?;
            let facts = Facts::decode(&inputs.bytes(circuit)?, &inputs.bytes(images)?, layers)
                .map_err(|e| format!("{circuit}: {e}\n"))?;
            Ok((values, facts))
        };
        let (parameters, facts) = match decoded() {
            Ok(decoded) => decoded,
            Err(error) => {
                out.push_str(&error);
                passed = false;
                continue;
            }
        };
        let expected = inputs
            .fails
            .get(&(variant.name.clone(), variant.pdk.clone()));
        // The variant's switches, which show that its parameters are its own.
        let switches = switches(&document, &parameters, Pdk::new(&variant.pdk));
        let shown: Vec<String> = switches
            .iter()
            .map(|(name, value)| {
                let value = value.map_or("unknown", |value| if value { "True" } else { "False" });
                format!("{name} {value}")
            })
            .collect();
        let shown = if shown.is_empty() {
            label.clone()
        } else {
            format!("{label}, where {}", shown.join(", "))
        };
        let report = check_variants(
            &text,
            &document,
            &[VariantFacts {
                name: label.clone(),
                parameters: &parameters,
                pdk: Pdk::new(&variant.pdk),
                facts: &facts,
            }],
        );
        unpaired.extend(report.unpaired);
        let diagnostics = report.diagnostics;
        match (diagnostics.is_empty(), expected) {
            (true, None) => out.push_str(&format!("  {shown}: passes\n")),
            (true, Some(_)) => {
                out.push_str(&format!(
                    "  {shown}: passes, where --fails says that it fails: drop it there\n"
                ));
                passed = false;
            }
            (false, expected) => {
                let as_listed = expected.is_some_and(|message| {
                    diagnostics.len() == 1 && diagnostics[0].message == *message
                });
                let verdict = match expected {
                    _ if as_listed => "fails, as --fails says".to_string(),
                    Some(message) => format!(
                        "fails otherwise than --fails says, which is with this alone: {message}"
                    ),
                    None => "fails".to_string(),
                };
                passed &= as_listed;
                out.push_str(&format!("  {shown}: {verdict}\n"));
                for diagnostic in diagnostics {
                    out.push_str(&diagnostic.render(name, &text));
                }
            }
        }
    }
    // The unpaired points, merged across the variants, against the golden
    // file.
    let actual: String = std::iter::once(format!(
        "{}# What {name}'s symmetry statements list, the points that none gives an image \
         and the free ends that none places, in the variants that pass, as \
         stick_diagrams_test writes them.\n",
        include_str!(env!("SPDX_HEADER")),
    ))
    .chain(
        Diagnostic::merge(unpaired)
            .iter()
            .map(|point| point.render(name, &text)),
    )
    .collect();
    match inputs.goldens.get(block) {
        None => {
            out.push_str(&format!("{name}: --unpaired names no golden file of it\n"));
            passed = false;
        }
        Some(golden) if inputs.update => {
            let Ok(workspace) = std::env::var("BUILD_WORKSPACE_DIRECTORY") else {
                out.push_str("--update writes into the source tree: run it with bazel run\n");
                return (out, false);
            };
            // The golden file's rlocation path is its repository's, then its
            // path in the source tree.
            let relative = golden
                .split_once('/')
                .map_or(golden.as_str(), |(_, path)| path);
            std::fs::write(std::path::Path::new(&workspace).join(relative), &actual)
                .expect("the golden file");
            out.push_str(&format!("wrote {relative}\n"));
        }
        Some(golden) => {
            let expected = inputs
                .path(golden)
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .unwrap_or_default();
            if expected != actual {
                out.push_str(&format!(
                    "{name}: its unpaired points differ from {golden}'s; they are now:\n{actual}\
                     If the change is intended, update the golden files with\n  \
                     bazel run //framework_tests/private:stick_diagrams_test -- --update\n"
                ));
                passed = false;
            }
        }
    }
    (out, passed)
}

fn main() -> ExitCode {
    let mut diagrams = Vec::new();
    let mut variants = Vec::new();
    let mut fails = BTreeMap::new();
    let mut goldens = BTreeMap::new();
    let mut pdk_descriptors = None;
    let mut update = false;
    for arg in std::env::args().skip(1) {
        if let Some(variant) = arg.strip_prefix("--variant=") {
            let parts: Vec<String> = variant.split(':').map(String::from).collect();
            let Ok([block, name, pdk, parameters, circuit, images, descriptor]) =
                <[String; 7]>::try_from(parts)
            else {
                eprintln!(
                    "{arg}: not --variant=block:variant:pdk:parameters:circuit:images:pdk_descriptor"
                );
                return ExitCode::from(2);
            };
            variants.push(Variant {
                block,
                name,
                pdk,
                files: [parameters, circuit, images, descriptor],
            });
        } else if let Some(failing) = arg.strip_prefix("--fails=") {
            let [name, pdk, message] = failing.splitn(3, ':').collect::<Vec<_>>()[..] else {
                eprintln!("{arg}: not --fails=variant:pdk:message");
                return ExitCode::from(2);
            };
            fails.insert((name.to_string(), pdk.to_string()), message.to_string());
        } else if let Some(golden) = arg.strip_prefix("--unpaired=") {
            let Some((block, path)) = golden.split_once(':') else {
                eprintln!("{arg}: not --unpaired=block:path");
                return ExitCode::from(2);
            };
            goldens.insert(block.to_string(), path.to_string());
        } else if let Some(path) = arg.strip_prefix("--pdk-descriptors=") {
            pdk_descriptors = Some(path.to_string());
        } else if arg == "--update" {
            update = true;
        } else {
            diagrams.push(arg);
        }
    }
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let Some(pdk_descriptors) = pdk_descriptors else {
        eprintln!("--pdk-descriptors is required");
        return ExitCode::from(2);
    };
    let pool = runfiles
        .rlocation(&pdk_descriptors)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| DescriptorPool::decode(&bytes).ok());
    let Some(pool) = pool else {
        eprintln!("{pdk_descriptors}: not a descriptor set in the runfiles");
        return ExitCode::from(2);
    };
    let inputs = Inputs {
        runfiles,
        pdk_pool: Arc::new(pool),
        variants,
        fails,
        goldens,
        update,
    };
    let mut failed = false;
    for arg in &diagrams {
        let (out, passed) = check(&inputs, arg);
        print!("{out}");
        failed |= !passed;
    }
    // Every variant is of a diagram, and every failure that --fails names
    // of a variant.
    let blocks: BTreeSet<String> = diagrams
        .iter()
        .filter_map(|arg| arg.split(':').next())
        .filter_map(|diagram| diagram.rsplit('/').next())
        .map(|name| name.trim_end_matches(".stk").to_string())
        .collect();
    for variant in &inputs.variants {
        if !blocks.contains(&variant.block) {
            println!(
                "{} on {}: its block has no diagram",
                variant.name, variant.pdk
            );
            failed = true;
        }
    }
    for (name, pdk) in inputs.fails.keys() {
        if !inputs
            .variants
            .iter()
            .any(|v| v.name == *name && v.pdk == *pdk)
        {
            println!("--fails={name}:{pdk} names no variant");
            failed = true;
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
