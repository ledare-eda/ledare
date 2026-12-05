// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The two steps on a stick diagram's text of a block's `<block>_stick_pin`
//! (ledare/layout/stick/pin/pin.py), which draws between them
//! (stick_format.md, "Pinning the lowering's choices"):
//!
//! ```text
//! stick_pin strip SCHEMA --switch=NAME --output=STRIPPED FILE
//! stick_pin pin SCHEMA --switch=NAME --stripped=STRIPPED
//!     --scope=<choices.binpb>:<expanded.binpb> ... --output=PINNED --report=REPORT FILE
//! ```
//!
//! `strip` refuses where the switch is false in the variant that SCHEMA
//! gives, where its pins wouldn't apply to their own source, and writes
//! FILE's canonical text without the pins under the switch, which a
//! lowering then draws free. `pin` takes the pins out of FILE again, checks
//! that the text is the one drawn, `STRIPPED`, and writes the rooms of vias'
//! cuts and the gaps that each scope's drawing chose (its `DiagramChoices`
//! and its `Expanded`, in binary) as pins, its canonical text to PINNED, and
//! what it pinned and left open, `PinReport` in binary, to REPORT, and in
//! words to stdout. SCHEMA is as `stick_check` takes it, with one variant:
//!
//! ```text
//! --descriptors=<descriptor set> --message=<parameters message's full name>
//! --pdks=gf180mcuD,sky130A --pdk-descriptors=<pdk.proto's descriptor set>
//! --variant=<name>:<pdk>:<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb>
//! ```
//!
//! Exits 1 where it refuses, with why on stderr, and 2 where its arguments
//! or its files don't read.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use choices_rust_proto::ledare::stick::DiagramChoices;
use expansion_rust_proto::ledare::stick::Expanded;
use stick_frontend::{DescriptorPool, DynamicMessage, Pdk, Schema};
use stick_pin::{Chosen, Refusal, holds, pin, strip, words};

/// A step's failure: a refusal, exit 1, or arguments or files that don't
/// read, exit 2.
enum Failed {
    Refused(String),
    Unread(String),
}

impl From<Refusal> for Failed {
    fn from(refusal: Refusal) -> Failed {
        Failed::Refused(refusal.words())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failed::Refused(words)) => {
            eprint!("{words}");
            ExitCode::FAILURE
        }
        Err(Failed::Unread(words)) => {
            eprintln!("stick_pin: {words}");
            ExitCode::from(2)
        }
    }
}

fn read_file(path: &str) -> Result<Vec<u8>, Failed> {
    std::fs::read(path).map_err(|e| Failed::Unread(format!("{path}: {e}")))
}

fn write_file(path: &str, data: &[u8]) -> Result<(), Failed> {
    std::fs::write(path, data).map_err(|e| Failed::Unread(format!("{path}: {e}")))
}

/// The flags given, `--name=value`, by name, each kept in order, and the
/// words that are no flag.
fn flags(args: &[String]) -> (BTreeMap<&str, Vec<&str>>, Vec<&str>) {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut words = Vec::new();
    for arg in args {
        match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => {
                found.entry(flag).or_default().push(value);
            }
            _ => words.push(arg.as_str()),
        }
    }
    (found, words)
}

/// The one value of `flag`.
fn one<'a>(flags: &BTreeMap<&str, Vec<&'a str>>, flag: &str) -> Result<&'a str, Failed> {
    match flags.get(flag).map(Vec::as_slice) {
        Some([value]) => Ok(value),
        Some([]) | None => Err(Failed::Unread(format!("{flag} is required"))),
        Some(_) => Err(Failed::Unread(format!("{flag} is given more than once"))),
    }
}

/// The schema that the flags give, and its descriptor pool.
fn schema(flags: &BTreeMap<&str, Vec<&str>>) -> Result<(Schema, Arc<DescriptorPool>), Failed> {
    let descriptors = one(flags, "--descriptors")?;
    let pool = Arc::new(
        DescriptorPool::decode_with_options(&read_file(descriptors)?, &build_decode::options())
            .map_err(|e| Failed::Unread(format!("{descriptors}: {e}")))?,
    );
    let pdks: Vec<Pdk> = one(flags, "--pdks")?.split(',').map(Pdk::new).collect();
    let schema = Schema::new(&pool, one(flags, "--message")?, &pdks).map_err(|found| {
        Failed::Unread(
            found
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    Ok((schema, pool))
}

/// `strip`: refuses a switch that is false in the variant, and writes the
/// text without its pins.
fn stripped(
    flags: &BTreeMap<&str, Vec<&str>>,
    file: &str,
    name: &str,
    text: &str,
    switch: &str,
) -> Result<(), Failed> {
    let (schema, pool) = schema(flags)?;
    let given = one(flags, "--variant")?;
    let parts: Vec<&str> = given.split(':').collect();
    let [variant, pdk, parameters, ..] = parts.as_slice() else {
        return Err(Failed::Unread(format!(
            "--variant={given}: not name:pdk:parameters:circuit:images:pdk_descriptor"
        )));
    };
    let message = one(flags, "--message")?;
    let mut values = DynamicMessage::new_by_name(pool, message)
        .ok_or_else(|| Failed::Unread(format!("the descriptor set has no {message}")))?;
    values
        .merge_with_options(&read_file(parameters)?, &build_decode::options())
        .map_err(|e| Failed::Unread(format!("{parameters}: {e}")))?;
    if holds(text, name, &schema, switch, &values, Pdk::new(*pdk))? == Some(false) {
        return Err(Failed::Refused(format!(
            "{file}: `{switch}` is false in {variant} on {pdk}, the variant that the run draws, \
             so pins under it wouldn't hold in their own drawing: draw a variant where it holds, \
             or give the pins another switch (`--when=`)\n"
        )));
    }
    let found = strip(text, name, &schema, switch)?;
    if found.removed > 0 {
        println!(
            "Took out {} pins under `{switch}` of an earlier run.",
            found.removed
        );
    }
    write_file(one(flags, "--output")?, found.text.as_bytes())
}

/// `pin`: the pins of each scope's drawing written into the text that was
/// drawn.
fn pinned(
    flags: &BTreeMap<&str, Vec<&str>>,
    file: &str,
    name: &str,
    text: &str,
    switch: &str,
) -> Result<(), Failed> {
    let (schema, _) = schema(flags)?;
    let found = strip(text, name, &schema, switch)?;
    let drawn = String::from_utf8(read_file(one(flags, "--stripped")?)?)
        .map_err(|e| Failed::Unread(format!("--stripped: {e}")))?;
    if drawn != found.text {
        return Err(Failed::Refused(format!(
            "{file} changed since its lowering drew it without its pins: run again\n"
        )));
    }
    let mut chosen = Vec::new();
    for scope in flags.get("--scope").map(Vec::as_slice).unwrap_or_default() {
        let Some((choices, expanded)) = scope.split_once(':') else {
            return Err(Failed::Unread(format!(
                "--scope={scope}: not <choices.binpb>:<expanded.binpb>"
            )));
        };
        chosen.push(Chosen {
            choices: build_decode::decode::<DiagramChoices>(&read_file(choices)?)
                .map_err(|e| Failed::Unread(format!("{choices}: {e}")))?,
            expanded: build_decode::decode::<Expanded>(&read_file(expanded)?)
                .map_err(|e| Failed::Unread(format!("{expanded}: {e}")))?,
        });
    }
    let written = pin(
        &found.text,
        name,
        &schema,
        switch,
        found.binding,
        &chosen,
        found.removed,
    )?;
    write_file(one(flags, "--output")?, written.text.as_bytes())?;
    write_file(one(flags, "--report")?, &written.report.encode_to_vec())?;
    print!("{}", words(&written.report, name));
    Ok(())
}

fn run() -> Result<(), Failed> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (flags, words) = flags(&args);
    let [step, file] = words.as_slice() else {
        return Err(Failed::Unread(
            "usage: stick_pin strip|pin SCHEMA --switch=NAME ... FILE".to_string(),
        ));
    };
    let text =
        String::from_utf8(read_file(file)?).map_err(|e| Failed::Unread(format!("{file}: {e}")))?;
    let name = Path::new(file)
        .file_name()
        .map_or_else(|| file.to_string(), |n| n.to_string_lossy().into_owned());
    let switch = one(&flags, "--switch")?;
    if !file_format::is_name(switch) {
        return Err(Failed::Unread(format!(
            "--switch={switch}: not a name that a formula may be bound to"
        )));
    }
    match *step {
        "strip" => stripped(&flags, file, &name, &text, switch),
        "pin" => pinned(&flags, file, &name, &text, switch),
        _ => Err(Failed::Unread(format!(
            "{step}: not a step, `strip` or `pin`"
        ))),
    }
}
