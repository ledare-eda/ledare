// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Makes the track merges that are known to pack the StrongARM and the folded
//! cascode better (proposals/done/stick_blocks.md, step 6b) on their diagrams in
//! stick/, as `stick_frontend::edit` makes them, and holds that each is
//! accepted: its text checks pass, its two tracks' wires don't pass each
//! other and its order agrees with the written order in each declared
//! variant of the block, and the merged diagram passes every check of each
//! variant and leaves no point without an image that the diagram paired.
//! An edit that `--refused` names is held to be refused, as a merge whose
//! order stands a wire right of one that the written order stands it left
//! of. The diagrams themselves stay as they are: a merge is the designer's to
//! accept into the text, from the search that proposes it.
//!
//! Its arguments:
//!
//! - `--diagram=block:diagram:descriptors:message:pdk,pdk`: the block's
//!   diagram's and its descriptor set's rlocation paths, the full name of its
//!   parameters message, and its PDKs;
//! - `--pdk-descriptors=path`: pdk.proto's descriptor set;
//! - `--variant=block:variant:pdk:parameters:circuit:images:pdk_descriptor`:
//!   a declared variant of the block, as stick_diagrams_test takes it;
//! - `--edit=block:words`: an edit of the block's diagram, in the words that
//!   `stick_edit` takes, which is accepted;
//! - `--refused=block:words`: one that is refused, in some variant.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, DynamicMessage, Edit, Facts, Pdk, PdkLayers, Schema, VariantFacts,
    check_variants, edit, read,
};

struct Diagram {
    path: String,
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
}

struct Variant {
    block: String,
    name: String,
    pdk: String,
    files: [String; 4],
}

fn main() -> ExitCode {
    let mut diagrams = BTreeMap::new();
    let mut variants = Vec::new();
    let mut edits = Vec::new();
    let mut pdk_descriptors = None;
    for arg in std::env::args().skip(1) {
        if let Some(value) = arg.strip_prefix("--diagram=") {
            let [block, path, descriptors, message, pdks] =
                value.split(':').collect::<Vec<_>>()[..]
            else {
                eprintln!("{arg}: not --diagram=block:diagram:descriptors:message:pdks");
                return ExitCode::from(2);
            };
            diagrams.insert(
                block.to_string(),
                Diagram {
                    path: path.to_string(),
                    descriptors: descriptors.to_string(),
                    message: message.to_string(),
                    pdks: pdks.split(',').map(Pdk::new).collect(),
                },
            );
        } else if let Some(value) = arg.strip_prefix("--variant=") {
            let parts: Vec<String> = value.split(':').map(String::from).collect();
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
        } else if let Some(value) = arg.strip_prefix("--edit=") {
            let Some((block, words)) = value.split_once(':') else {
                eprintln!("{arg}: not --edit=block:words");
                return ExitCode::from(2);
            };
            edits.push((block.to_string(), words.to_string(), true));
        } else if let Some(value) = arg.strip_prefix("--refused=") {
            let Some((block, words)) = value.split_once(':') else {
                eprintln!("{arg}: not --refused=block:words");
                return ExitCode::from(2);
            };
            edits.push((block.to_string(), words.to_string(), false));
        } else if let Some(path) = arg.strip_prefix("--pdk-descriptors=") {
            pdk_descriptors = Some(path.to_string());
        } else {
            eprintln!("{arg}: not an argument of stick_edits_test");
            return ExitCode::from(2);
        }
    }
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let bytes = |rlocation: &str| -> Vec<u8> {
        let path = runfiles
            .rlocation(rlocation)
            .unwrap_or_else(|| panic!("{rlocation} is not in the runfiles"));
        std::fs::read(path).unwrap_or_else(|e| panic!("{rlocation}: {e}"))
    };
    let pdk_pool = Arc::new(
        DescriptorPool::decode(&bytes(&pdk_descriptors.expect("--pdk-descriptors")))
            .expect("pdk.proto's descriptor set"),
    );
    let mut failed = false;
    for (block, words, accepted) in &edits {
        let diagram = &diagrams[block];
        let name = diagram.path.rsplit('/').next().unwrap_or(&diagram.path);
        let one = Edit::parse(&words.split_whitespace().collect::<Vec<_>>())
            .unwrap_or_else(|e| panic!("{words}: {e}"));
        let pool = Arc::new(
            DescriptorPool::decode(&bytes(&diagram.descriptors)).expect("the block's descriptors"),
        );
        let schema = Schema::new(&pool, &diagram.message, &diagram.pdks).expect("its schema");
        let text = String::from_utf8(bytes(&diagram.path)).expect("the diagram");
        let document = read(&text, &schema).expect("the diagram reads");
        let inputs: Vec<(String, DynamicMessage, Pdk, Facts)> = variants
            .iter()
            .filter(|v| v.block == *block)
            .map(|v| {
                let [parameters, circuit, images, descriptor] = &v.files;
                let mut values = DynamicMessage::new_by_name(pool.clone(), &diagram.message)
                    .expect("the parameters message");
                values.merge(&bytes(parameters)).expect("its parameters");
                let layers = PdkLayers::decode(&pdk_pool, &bytes(descriptor)).expect("its PDK");
                let facts = Facts::decode(&bytes(circuit), &bytes(images), layers)
                    .expect("its circuit and images");
                (
                    format!("{} on {}", v.name, v.pdk),
                    values,
                    Pdk::new(&v.pdk),
                    facts,
                )
            })
            .collect();
        let facts: Vec<VariantFacts> = inputs
            .iter()
            .map(|(name, parameters, pdk, facts)| VariantFacts {
                name: name.clone(),
                parameters,
                pdk: pdk.clone(),
                facts,
            })
            .collect();
        let before = check_variants(&text, &document, &facts);
        if before.passed.len() != facts.len() || facts.is_empty() {
            println!(
                "{name}: passes in {} of its {} variants before the edit, where \
                 stick_diagrams_test holds that it passes in each",
                before.passed.len(),
                facts.len()
            );
            failed = true;
            continue;
        }
        match edit(&text, &document, std::slice::from_ref(&one), &facts) {
            Ok(_) if !accepted => {
                println!("{name}: `{one}` is accepted, where --refused says that it is refused");
                failed = true;
            }
            Err(refusal) if !accepted => {
                println!("{name}: `{one}` is refused, as --refused says:");
                for diagnostic in &refusal.diagnostics {
                    print!("{}", diagnostic.render(name, &refusal.text));
                }
            }
            Ok((edited, merged)) => {
                let after = check_variants(&edited, &merged, &facts);
                if after.passed.len() == facts.len() {
                    println!(
                        "{name}: `{one}` is accepted, and the merged diagram passes in {}",
                        after.passed.join(", ")
                    );
                } else {
                    println!("{name}: `{one}` is accepted, but fails a variant after it");
                    failed = true;
                }
            }
            Err(refusal) => {
                println!("{name}: `{one}` is refused:");
                for diagnostic in &refusal.diagnostics {
                    print!("{}", diagnostic.render(name, &refusal.text));
                }
                failed = true;
            }
        }
    }
    if edits.is_empty() {
        println!("no --edit");
        failed = true;
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
