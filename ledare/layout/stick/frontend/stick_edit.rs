// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Makes a track edit on a stick diagram (stick_format.md, "Editing tracks"):
//! a track moved within its list, two neighbouring tracks merged, or one
//! split. Given only the file, it reads the file's shape alone, as `stick_fmt`
//! does, and makes the checks that the text alone shows
//! ([`stick_frontend::edit_text`]). Given the block's schema and its declared
//! variants, as a block's `<block>_stick_edit` gives them
//! (ledare/layout/stick/edit.py), it reads the diagram with the schema and
//! makes the edit with [`stick_frontend::edit`]: a merge's wires as each
//! variant stands them, and `resolve` of the result in every variant that the
//! diagram passes in. Writes the canonical text to stdout, or in place with
//! `--in-place`; prints why the edit is refused, or why the file doesn't read,
//! and exits 1; exits 2 where its arguments don't read or its files can't be
//! read.
//!
//! ```text
//! stick_edit [--in-place] [--subcell=DEF] [SCHEMA] FILE move TRACK --above=OTHER | --below=OTHER
//! stick_edit [--in-place] [--subcell=DEF] [SCHEMA] FILE merge UPPER LOWER --order=upper,lower,...
//! stick_edit [--in-place] [--subcell=DEF] [SCHEMA] FILE split TRACK NEW --above | --below --wires=N,...
//! ```
//!
//! `--subcell=DEF` names the scope whose tracks the edit names, the subcell
//! `def DEF():`'s; without it, the block's own layout's. The edit rewrites
//! references within that scope alone (stick_format.md, "Subcells").
//!
//! where `SCHEMA` is, as `stick_check` takes them:
//!
//! ```text
//! --descriptors=<descriptor set> --message=<parameters message's full name>
//! --pdks=gf180mcuD,sky130A --pdk-descriptors=<pdk.proto's descriptor set>
//! --variant=<name>:<pdk>:<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb> ...
//! ```
//!
//! Under `bazel run`, a relative `FILE` is of the directory that it runs
//! from.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, Diagnostic, DynamicMessage, Edit, Facts, Pdk, PdkLayers, Schema, VariantFacts,
    edit_in, edit_text_in, read,
};

/// The flags that give the block's schema and its variants, which the edit's
/// own flags never are.
const SCHEMA: [&str; 5] = [
    "--descriptors",
    "--message",
    "--pdks",
    "--pdk-descriptors",
    "--variant",
];

/// The block's schema and its variants' files, as `stick_check` takes them.
struct Block {
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: String,
    variants: Vec<[String; 6]>,
}

impl Block {
    /// Of the flags of `SCHEMA` in `flags`, by name, `--variant` repeated;
    /// None where none is given.
    fn of(flags: &[(&str, &str)]) -> Result<Option<Block>, String> {
        if flags.is_empty() {
            return Ok(None);
        }
        let one = |name: &str| -> Result<String, String> {
            let mut found = flags.iter().filter(|(n, _)| *n == name);
            match (found.next(), found.next()) {
                (Some((_, value)), None) => Ok((*value).to_string()),
                (None, _) => Err(format!("{name} is required with the block's schema")),
                (Some(_), Some(_)) => Err(format!("{name} is given twice")),
            }
        };
        let mut variants = Vec::new();
        for (_, value) in flags.iter().filter(|(n, _)| *n == "--variant") {
            let parts: Vec<String> = value.split(':').map(String::from).collect();
            let Ok(parts) = <[String; 6]>::try_from(parts) else {
                return Err(format!(
                    "--variant={value}: not name:pdk:parameters:circuit:images:pdk_descriptor"
                ));
            };
            variants.push(parts);
        }
        Ok(Some(Block {
            descriptors: one("--descriptors")?,
            message: one("--message")?,
            pdks: one("--pdks")?.split(',').map(Pdk::new).collect(),
            pdk_descriptors: one("--pdk-descriptors")?,
            variants,
        }))
    }
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// Each of `diagnostics` at its place in `text`, the file `file`, on stderr.
fn print(file: &str, text: &str, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        eprint!("{}", diagnostic.render(file, text));
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("stick_edit: {error}");
            ExitCode::from(2)
        }
    }
}

/// The edit made, or refused (false); an Err where the arguments or the
/// files don't read.
fn run() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let in_place = args.iter().any(|a| a == "--in-place");
    let mut schema: Vec<(&str, &str)> = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    let mut subcell: Option<&str> = None;
    for arg in args.iter().filter(|a| *a != "--in-place") {
        match arg.split_once('=') {
            Some((flag, value)) if SCHEMA.contains(&flag) => schema.push((flag, value)),
            Some(("--subcell", _)) if subcell.is_some() => {
                return Err("--subcell is given twice".to_string());
            }
            Some(("--subcell", value)) => subcell = Some(value),
            _ => words.push(arg),
        }
    }
    let block = Block::of(&schema)?;
    let Some((file, words)) = words.split_first() else {
        return Err(
            "usage: stick_edit [--in-place] [--subcell=DEF] [SCHEMA] FILE EDIT...".to_string(),
        );
    };
    let one = Edit::parse(words)?;
    let mut path = PathBuf::from(file);
    if path.is_relative()
        && let Ok(directory) = std::env::var("BUILD_WORKING_DIRECTORY")
    {
        path = PathBuf::from(directory).join(path);
    }
    let text = std::fs::read_to_string(&path).map_err(|error| format!("{file}: {error}"))?;
    let edited = match block {
        None => match edit_text_in(&text, subcell, &one) {
            Ok(edited) => edited,
            Err(diagnostics) => {
                print(file, &text, &diagnostics);
                return Ok(false);
            }
        },
        Some(block) => {
            let pool = Arc::new(
                DescriptorPool::decode_with_options(
                    &read_file(&block.descriptors)?,
                    &build_decode::options(),
                )
                .map_err(|e| format!("{}: {e}", block.descriptors))?,
            );
            let pdk_pool = Arc::new(
                DescriptorPool::decode_with_options(
                    &read_file(&block.pdk_descriptors)?,
                    &build_decode::options(),
                )
                .map_err(|e| format!("{}: {e}", block.pdk_descriptors))?,
            );
            let schema = Schema::new(&pool, &block.message, &block.pdks).map_err(|found| {
                found
                    .iter()
                    .map(|d| d.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
            let document = match read(&text, &schema) {
                Ok(document) => document,
                Err(diagnostics) => {
                    print(file, &text, &diagnostics);
                    return Ok(false);
                }
            };
            let mut inputs = Vec::new();
            for [variant, pdk, parameters, circuit, images, descriptor] in &block.variants {
                let mut message = DynamicMessage::new_by_name(pool.clone(), &block.message)
                    .ok_or_else(|| format!("the descriptor set has no {}", block.message))?;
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
            match edit_in(&text, &document, subcell, &[one], &variants) {
                Ok((edited, _)) => edited,
                Err(refusal) => {
                    print(file, &refusal.text, &refusal.diagnostics);
                    return Ok(false);
                }
            }
        }
    };
    if in_place {
        std::fs::write(&path, edited).map_err(|error| format!("{file}: {error}"))?;
    } else {
        print!("{edited}");
    }
    Ok(true)
}
