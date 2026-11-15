//! Expands a stick diagram in one variant of its block on its placed rows
//! (proposals/stick_blocks.md, step 2): reads the diagram, evaluates its
//! formulas in the variant, resolves it there with every check of
//! stick_format.md's "Each variant checks", and writes the graph that it
//! makes on the rows, with each name's provenance, a binary
//! `ledare.stick.Expanded` (expansion.proto). Its rows, a binary
//! `ledare.rows.Rows` (rows/placed.proto), are those that the rows'
//! placement places from the variant's declarations, which
//! `stick_declarations` writes, before any lowering widens a gap. Where the
//! diagram fails in the variant, or the expansion refuses it on the rows,
//! prints each diagnostic at its place and exits 1, writing nothing; exits
//! 2 where its inputs don't read. It is a step with protobuf in and out, as
//! the lowering's program is.
//!
//! Usage:
//!
//! ```text
//! stick_expand --diagram=<block>.stk --descriptors=<descriptor set>
//!     --message=<parameters message's full name> --pdks=gf180mcuD,sky130A
//!     --pdk-descriptors=<pdk.proto's descriptor set>
//!     --variant=<name>:<pdk>:<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb>
//!     --rows=<rows.binpb> --output=<expanded.binpb>
//! ```
//!
//! The variant's files are what its block's targets write, as
//! `stick_check` and `stick_declarations` read them. With `--text=<path>`,
//! it writes the `Expanded` as text there too, as the fixtures' golden
//! holds it (`stick_expansion::text::describe`), which ic/framework_tests'
//! golden of the seven diagrams' expansions holds.
//!
//! For tests alone, `--leave-out=symmetry,statements,cuts`, or some of
//! those words, has it leave out what the diagram holds of those kinds,
//! which steps 2e and 2f draw, rather than refuse it
//! (`stick_expansion::expand_leaving_out`): 2c's harness, which draws the
//! seven example diagrams before those steps land. It prints a line `left
//! out: <kind>` for each kind that the variant holds and it left out,
//! before any diagnostic, so that a test records what its graph lacks. The
//! default leaves nothing out. Each of 2e and 2f removes its kind, as 2d
//! removed the orders', and 2f the flag.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use placed_rust_proto::ledare::rows::Rows;
use stick_expansion::NotYet;
use stick_frontend::{
    DescriptorPool, Diagnostic, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read,
    resolve, switches,
};

struct Args {
    diagram: String,
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: String,
    variant: [String; 6],
    rows: String,
    output: String,
    /// The kinds to leave out rather than refuse, for tests alone.
    leave_out: BTreeSet<NotYet>,
    /// Where to write the `Expanded` as text too, if anywhere.
    text: Option<String>,
}

fn args() -> Result<Args, String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        flags.insert(flag.to_string(), value.to_string());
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
    let leave_out = match flags.remove("--leave-out") {
        None => BTreeSet::new(),
        Some(words) => words
            .split(',')
            .map(|word| {
                NotYet::of_word(word).ok_or_else(|| {
                    let known: Vec<&str> = NotYet::ALL.iter().map(|k| k.word()).collect();
                    format!(
                        "--leave-out={words}: {word:?} is no kind that it leaves out, \
                         which are {}",
                        known.join(", ")
                    )
                })
            })
            .collect::<Result<_, _>>()?,
    };
    let text = flags.remove("--text");
    let mut take = |flag: &str| {
        flags
            .remove(flag)
            .ok_or_else(|| format!("{flag} is required"))
    };
    Ok(Args {
        leave_out,
        text,
        diagram: take("--diagram")?,
        descriptors: take("--descriptors")?,
        message: take("--message")?,
        pdks: take("--pdks")?.split(',').map(Pdk::new).collect(),
        pdk_descriptors: take("--pdk-descriptors")?,
        variant,
        rows: take("--rows")?,
        output: take("--output")?,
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
    let found = read(&text, &schema).and_then(|document| {
        let pdk = Pdk::new(pdk);
        let evaluated = evaluate(&document, &values, pdk.clone())?;
        let switches = switches(&document, &values, pdk);
        let resolved = resolve(&document, &switches, &evaluated, &facts)?;
        for kind in stick_expansion::not_yet_held(&resolved) {
            if args.leave_out.contains(&kind) {
                println!("left out: {}", kind.word());
            }
        }
        stick_expansion::expand_leaving_out(&resolved, &rows, &facts, &args.leave_out)
    });
    match found {
        Ok(expanded) => {
            std::fs::write(&args.output, expanded.encode_to_vec())
                .map_err(|e| format!("{}: {e}", args.output))?;
            if let Some(path) = &args.text {
                let described = stick_expansion::text::describe(&expanded, name, &text);
                std::fs::write(path, described).map_err(|e| format!("{path}: {e}"))?;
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
