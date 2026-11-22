//! Expands a stick diagram in one variant of its block on its placed rows
//! (proposals/done/stick_blocks.md, step 2): reads the diagram, evaluates its
//! formulas in the variant, resolves it there with every check of
//! stick_format.md's "Each variant checks", and writes the graph that it
//! makes on the rows, with each name's provenance, a binary
//! `ledare.stick.Expanded` (expansion.proto), with the statements, the
//! abutting edges, the pins' places and the layers left open that the
//! caller states on the layout. Its rows, a binary `ledare.rows.Rows` (rows/placed.proto), are
//! those that the rows' placement places from the variant's declarations,
//! which `stick_declarations` writes, before any lowering widens a gap. Where the
//! diagram fails in the variant, or the expansion refuses it on the rows,
//! prints each diagnostic at its place and exits 1, writing nothing; exits
//! 2 where its inputs don't read. Where it expands, it prints the cells'
//! pins that no symmetry statement gives an image as placed
//! (`Expanded.unpaired`), each at what takes it, and exits 0. It is a step
//! with protobuf in and out, as the lowering's program is.
//!
//! Usage:
//!
//! ```text
//! stick_expand --diagram=<block>.stk --descriptors=<descriptor set>
//!     --message=<parameters message's full name> --pdks=gf180mcuD,sky130A
//!     --pdk-descriptors=<pdk.proto's descriptor set>
//!     --variant=<name>:<pdk>:<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb>
//!     --rows=<rows.binpb> --output=<expanded.binpb>
//!     [--part=<part.binpb> [--callee=<part.binpb> ...] | --subcells=<directory>]
//! ```
//!
//! The variant's files are what its block's targets write, as
//! `stick_check` and `stick_declarations` read them. With `--text=<path>`,
//! it writes the `Expanded` as text there too, as the fixtures' golden
//! holds it (`expanded_text::describe`), which framework_tests' golden of
//! the seven diagrams' expansions holds.
//!
//! With `--free=<track>,...` or `--free=*`, it leaves out the orders between
//! each two of those tracks, or of all, that the written order binds
//! (`stick_expansion::expand_freeing`): the search's own mode, which no
//! build, nor the harness's draw, nor the framework's entry passes, and
//! which the `Expanded` records (`freed`).
//!
//! A scope of a diagram with subcells is expanded from its derived source,
//! which `stick_declarations` writes (stick_format.md, "Subcells"):
//! `--part=<part.binpb>`, a subcell's part in the variant, reads
//! `--diagram` as that subcell's derived source, its diagnostics naming the
//! subcell and a line of it, "compensation:4", each subcell that it calls,
//! of the level below its own, given its part, a `--callee=<part.binpb>`
//! each, as `stick_declarations` writes them (`level_<k>/<def>/part.binpb`),
//! each that its part names and no other, whose pins the row of cells that
//! calls it takes as its contacts; and `--subcells=<dir>`, the
//! directory that `stick_declarations` writes, reads it as the block's own
//! layout's derived source, each subcell that it calls in the variant of
//! the part in `<dir>/level_1/<def>/part.binpb`, whose pins the row of cells
//! that calls it takes as its contacts. A directory that isn't there is
//! one of no subcells, as the build gives none for a level that no subcell
//! reaches.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use placed_rust_proto::ledare::rows::Rows;
use stick_frontend::{
    DescriptorPool, Diagnostic, DynamicMessage, Facts, Part, Pdk, PdkLayers, Schema, Scope, Span,
    read_resolved,
};

/// The line, from 1, of the byte `at` of `text`.
fn line_of(text: &str, at: u32) -> usize {
    text.as_bytes()[..(at as usize).min(text.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

struct Args {
    diagram: String,
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: String,
    variant: [String; 6],
    rows: String,
    output: String,
    /// Where to write the `Expanded` as text too, if anywhere.
    text: Option<String>,
    /// What the search frees.
    free: stick_expansion::Free,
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
    let mut callees = Vec::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == "--callee" {
            callees.push(value.to_string());
            continue;
        }
        flags.insert(flag.to_string(), value.to_string());
    }
    let part = flags.remove("--part");
    let subcells = flags.remove("--subcells");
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
    let variant = flags
        .remove("--variant")
        .ok_or_else(|| "--variant is required".to_string())?;
    let parts: Vec<String> = variant.split(':').map(String::from).collect();
    let Ok(variant) = <[String; 6]>::try_from(parts) else {
        return Err(format!(
            "--variant={variant}: not name:pdk:parameters:circuit:images:pdk_descriptor"
        ));
    };
    let text = flags.remove("--text");
    let free = match flags.remove("--free").as_deref() {
        None => stick_expansion::Free::Nothing,
        Some("*") => stick_expansion::Free::All,
        Some(labels) => stick_expansion::Free::Tracks(
            labels
                .split(',')
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect(),
        ),
    };
    let mut take = |flag: &str| {
        flags
            .remove(flag)
            .ok_or_else(|| format!("{flag} is required"))
    };
    let args = Args {
        text,
        free,
        part,
        subcells,
        callees,
        diagram: take("--diagram")?,
        descriptors: take("--descriptors")?,
        message: take("--message")?,
        pdks: take("--pdks")?.split(',').map(Pdk::new).collect(),
        pdk_descriptors: take("--pdk-descriptors")?,
        variant,
        rows: take("--rows")?,
        output: take("--output")?,
    };
    if let Some(flag) = flags.keys().next() {
        return Err(format!("{flag}: no flag that it takes"));
    }
    Ok(args)
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("stick_expand: {error}");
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
    let rows = Rows::decode_from_slice(&read_file(&args.rows)?)
        .map_err(|e| format!("{}: {e}", args.rows))?;
    let label = format!("{variant} on {pdk}");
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
    // A subcell's derived source is named after it in its diagnostics.
    let name = part.as_ref().map_or(name, |p| p.name.as_str());
    let scope = match (&part, &callees) {
        (Some(part), _) => Some(Scope::Subcell(part, &called)),
        (None, Some(callees)) => Some(Scope::Block(callees)),
        (None, None) => None,
    };
    let found = read_resolved(&text, &schema, &values, Pdk::new(pdk), &facts, scope)
        .and_then(|resolved| stick_expansion::expand_freeing(&resolved, &rows, &facts, &args.free));
    match found {
        Ok(expanded) => {
            std::fs::write(&args.output, expanded.encode_to_vec())
                .map_err(|e| format!("{}: {e}", args.output))?;
            if let Some(path) = &args.text {
                let described = expanded_text::describe(&expanded, name, &text);
                std::fs::write(path, described).map_err(|e| format!("{path}: {e}"))?;
            }
            // The cells' pins that no symmetry statement gives an image,
            // listed and never refused, in the words and the form in which
            // `stick_check` lists the points that the front end finds so.
            if !expanded.unpaired.is_empty() {
                println!("The cells' pins that no symmetry statement gives an image:");
                for unpaired in &expanded.unpaired {
                    let line = line_of(&text, unpaired.statement_start);
                    let listed = Diagnostic::new(
                        Span::new(unpaired.start, unpaired.end),
                        format!(
                            "{} has no image under the symmetry statement at line {line} that \
                             compares it, as the rows place it",
                            unpaired.pin
                        ),
                    )
                    .in_variant(&label);
                    print!("{}", listed.render(name, &text));
                }
            }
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
