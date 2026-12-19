// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The finish's program (proposals/done/procedural_schematics.md, "Step 7 in
//! detail"): finishes the declarations that the host wrote of a schematic
//! script in one variant of its block, on the PDK's descriptor and the
//! children's circuits (`procedural_finish`), and writes the package,
//! canonical, a binary `ledare.Package`; the images of its nets under its
//! schematic's pairs, a binary `ledare.NetImages`, as the circuit writer
//! writes net images (`ledare/circuit/net_images.py`); and, where asked, each
//! intent as expanded with its source, a binary
//! `ledare.procedural.IntentSources`; and exits 0. Where the script fails,
//! it writes nothing, prints each error at its place, or at none, on stdout
//! and exits 1; where its inputs don't read, or aren't the host's and the
//! build's, it says so on stderr and exits 2.
//!
//! Usage:
//!
//! ```text
//! script_circuit --declarations=<declarations.binpb> --script=<script.schi.star>
//!     --pdk-descriptor=<pdk.binpb>
//!     [--child=<field>=<schematic_circuit.binpb> ...]
//!     --circuit=<circuit.binpb> --images=<net_images.binpb>
//!     [--sources=<intent_sources.binpb>]
//! ```
//!
//! `--script` is the script whose text the declarations' places are in.
//! `--child` comes once for each field that the block's BUILD names in
//! `children`. `--sources` is a generator's in Python alone: the build's
//! action doesn't ask, so no output of it depends on the sources.

use std::collections::BTreeMap;
use std::process::ExitCode;

use buffa::Message;
use circuit::images;
use circuit_rust_proto::ledare::Package;
use declarations_rust_proto::ledare::procedural::{Declarations, IntentSource, IntentSources};
use pdk_classes::Pdk;
use procedural_finish::{Failed, finish};

/// The flags that are given once each, and whether each is required.
const FLAGS: &[(&str, bool)] = &[
    ("--declarations", true),
    ("--script", true),
    ("--pdk-descriptor", true),
    ("--circuit", true),
    ("--images", true),
    ("--bindings", false),
    ("--sources", false),
];

struct Args {
    flags: BTreeMap<&'static str, String>,
    children: BTreeMap<String, String>,
}

impl Args {
    /// The value of a required flag, which [`args`] holds given.
    fn get(&self, flag: &str) -> Result<&str, String> {
        self.flags
            .get(flag)
            .map(String::as_str)
            .ok_or_else(|| format!("{flag} is required"))
    }
}

fn args() -> Result<Args, String> {
    let mut flags = BTreeMap::new();
    let mut children = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == "--child" {
            let Some((field, path)) = value.split_once('=') else {
                return Err(format!(
                    "{arg}: not --child=<field>=<schematic_circuit.binpb>"
                ));
            };
            if children
                .insert(field.to_string(), path.to_string())
                .is_some()
            {
                return Err(format!("--child gives the child `{field}` twice"));
            }
            continue;
        }
        let Some((known, _)) = FLAGS.iter().find(|(known, _)| *known == flag) else {
            return Err(format!("{flag} is no flag of script_circuit"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some((missing, _)) = FLAGS
        .iter()
        .find(|(flag, required)| *required && !flags.contains_key(*flag))
    {
        return Err(format!("{missing} is required"));
    }
    Ok(Args { flags, children })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn write_file(path: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("script_circuit: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args = args()?;
    let path = args.get("--declarations")?;
    let declarations = build_decode::decode::<Declarations>(&read_file(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let script = args.get("--script")?;
    let text = String::from_utf8(read_file(script)?).map_err(|e| format!("{script}: {e}"))?;
    let descriptor = args.get("--pdk-descriptor")?;
    let pdk = build_decode::decode::<pdk_rust_proto::ledare::Pdk>(&read_file(descriptor)?)
        .map_err(|e| format!("{descriptor}: {e}"))
        .and_then(|decoded| Pdk::new(decoded).map_err(|e| format!("{descriptor}: {e}")))?;
    let mut children = BTreeMap::new();
    for (field, path) in &args.children {
        let package = build_decode::decode::<Package>(&read_file(path)?)
            .map_err(|e| format!("{path}: {e}"))?;
        children.insert(field.clone(), package);
    }
    let finished = match finish(&declarations, &text, &pdk, &children) {
        Ok(finished) => finished,
        Err(Failed::Script(words)) => {
            print!("{words}");
            return Ok(false);
        }
        Err(Failed::Caller(words)) => return Err(format!("{path}: {words}")),
    };
    let package = &finished.package;
    // A validated package's images fail on nothing that it holds.
    let images = images::images(package, &package.top)
        .map_err(|failure| format!("{path}: the images of {}: {failure}", package.top))?;
    write_file(args.get("--circuit")?, &package.encode_to_vec())?;
    write_file(args.get("--images")?, &images.encode_to_vec())?;
    if let Some(bindings) = args.flags.get("--bindings") {
        write_file(bindings, &finished.bindings.encode_to_vec())?;
    }
    if let Some(sources) = args.flags.get("--sources") {
        let written = IntentSources {
            intents: finished
                .sources
                .into_iter()
                .map(|sourced| IntentSource {
                    source: sourced.source.to_string(),
                    intent: buffa::MessageField::some(sourced.intent),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        write_file(sources, &written.encode_to_vec())?;
    }
    Ok(true)
}
