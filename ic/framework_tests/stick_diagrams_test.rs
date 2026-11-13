//! Reads each of the stick diagrams in stick/ with its block's schema, holds
//! that it prints back to itself byte for byte, and evaluates it in each
//! declared variant of its block, on each of the block's PDKs: every formula
//! evaluates and every `require` holds, but in the variants that `--fails`
//! names, where the test holds that the diagram fails with that diagnostic
//! alone.
//!
//! Its arguments:
//!
//! - `diagram:descriptors:message:pdk,pdk`: the diagram's and the descriptor
//!   set's rlocation paths, the full name of the block's parameters message,
//!   and its PDKs;
//! - `--variant=block:variant:pdk:parameters`: a variant of the block whose
//!   diagram is `<block>.stk`, by its target's name, on a PDK, and the
//!   rlocation path of its parameters in binary;
//! - `--fails=variant:pdk:message`: a variant in which the diagram fails,
//!   with the one diagnostic whose message is `message`, until
//!   step 4 of proposals/stick.md corrects it.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::sync::Arc;

use stick::{
    DescriptorPool, Diagnostic, DynamicMessage, Pdk, Schema, evaluate, print, read, switches,
};

struct Variant {
    block: String,
    name: String,
    pdk: String,
    parameters: String,
}

/// Reads `arg`'s diagram, and evaluates it in each of `variants` that is its
/// block's. What it prints, and whether it passes.
fn check(
    runfiles: &runfiles::Runfiles,
    arg: &str,
    variants: &[Variant],
    fails: &BTreeMap<(String, String), String>,
) -> (String, bool) {
    let [diagram, descriptors, message, pdks] = arg.split(':').collect::<Vec<_>>()[..] else {
        return (
            format!("{arg}: not diagram:descriptors:message:pdks\n"),
            false,
        );
    };
    let path = |rlocation: &str| {
        runfiles
            .rlocation(rlocation)
            .ok_or_else(|| format!("{rlocation} is not in the runfiles\n"))
    };
    let name = diagram.rsplit('/').next().unwrap_or(diagram);
    let block = name.trim_end_matches(".stk");
    let read_diagram = || -> Result<_, String> {
        let bytes =
            std::fs::read(path(descriptors)?).map_err(|e| format!("{descriptors}: {e}\n"))?;
        let pool =
            Arc::new(DescriptorPool::decode(&bytes).map_err(|e| format!("{descriptors}: {e}\n"))?);
        let pdks: Vec<Pdk> = pdks.split(',').map(Pdk::new).collect();
        let render = |text: &str, diagnostics: Vec<Diagnostic>| {
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.render(name, text))
                .collect::<String>()
        };
        let schema = Schema::new(&pool, message, &pdks).map_err(|d| render("", d))?;
        let text =
            std::fs::read_to_string(path(diagram)?).map_err(|e| format!("{diagram}: {e}\n"))?;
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
    for variant in variants.iter().filter(|variant| variant.block == block) {
        let label = format!("{} on {}", variant.name, variant.pdk);
        let decoded = path(&variant.parameters).and_then(|file| {
            let bytes =
                std::fs::read(file).map_err(|e| format!("{}: {e}\n", variant.parameters))?;
            let mut parameters = DynamicMessage::new_by_name(pool.clone(), message)
                .ok_or_else(|| format!("the descriptor set has no {message}\n"))?;
            parameters
                .merge(&bytes)
                .map_err(|e| format!("{}: {e}\n", variant.parameters))?;
            Ok(parameters)
        });
        let parameters = match decoded {
            Ok(parameters) => parameters,
            Err(error) => {
                out.push_str(&error);
                passed = false;
                continue;
            }
        };
        let expected = fails.get(&(variant.name.clone(), variant.pdk.clone()));
        // The variant's switches, which show that its parameters are its own.
        let switches = switches(&document, &parameters, Pdk::new(&variant.pdk));
        let shown: Vec<String> = switches
            .iter()
            .map(|(name, value)| {
                let value = value.map_or("unknown", |value| if value { "True" } else { "False" });
                format!("{name} {value}")
            })
            .collect();
        let label = if shown.is_empty() {
            label
        } else {
            format!("{label}, where {}", shown.join(", "))
        };
        match (
            evaluate(&document, &parameters, Pdk::new(&variant.pdk)),
            expected,
        ) {
            (Ok(_), None) => out.push_str(&format!("  {label}: evaluates\n")),
            (Ok(_), Some(_)) => {
                out.push_str(&format!(
                    "  {label}: evaluates, where --fails says that it fails: drop it there\n"
                ));
                passed = false;
            }
            (Err(diagnostics), expected) => {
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
                out.push_str(&format!("  {label}: {verdict}\n"));
                let variant = format!("{} on {}", variant.name, variant.pdk);
                for diagnostic in diagnostics {
                    out.push_str(&diagnostic.in_variant(&variant).render(name, &text));
                }
            }
        }
    }
    (out, passed)
}

fn main() -> ExitCode {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let mut diagrams = Vec::new();
    let mut variants = Vec::new();
    let mut fails = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        if let Some(variant) = arg.strip_prefix("--variant=") {
            let [block, name, pdk, parameters] = variant.split(':').collect::<Vec<_>>()[..] else {
                eprintln!("{arg}: not --variant=block:variant:pdk:parameters");
                return ExitCode::from(2);
            };
            variants.push(Variant {
                block: block.to_string(),
                name: name.to_string(),
                pdk: pdk.to_string(),
                parameters: parameters.to_string(),
            });
        } else if let Some(failing) = arg.strip_prefix("--fails=") {
            let [name, pdk, message] = failing.splitn(3, ':').collect::<Vec<_>>()[..] else {
                eprintln!("{arg}: not --fails=variant:pdk:message");
                return ExitCode::from(2);
            };
            fails.insert((name.to_string(), pdk.to_string()), message.to_string());
        } else {
            diagrams.push(arg);
        }
    }
    let mut failed = false;
    for arg in &diagrams {
        let (out, passed) = check(&runfiles, arg, &variants, &fails);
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
    for variant in &variants {
        if !blocks.contains(&variant.block) {
            println!(
                "{} on {}: its block has no diagram",
                variant.name, variant.pdk
            );
            failed = true;
        }
    }
    for (name, pdk) in fails.keys() {
        if !variants.iter().any(|v| v.name == *name && v.pdk == *pdk) {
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
