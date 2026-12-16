// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the rows' declarations of a stick diagram in one variant of its
//! block (proposals/done/stick_blocks.md, step 1): reads the diagram, evaluates
//! its formulas in the variant, resolves it there with every check of
//! stick_format.md's "Each variant checks", and writes the declarations
//! that the rows' placement reads, a binary `ledare.rows.Declarations`
//! (rows/declarations.proto), and beside them the statements that the rows
//! draw by, which the caller states before it places them, a binary
//! `ledare.Statements` (statements.proto;
//! `stick_expansion::statements::rows_statements`). Where the diagram fails
//! in the variant, or the rows' crate refuses its declarations, prints each
//! diagnostic at its place and exits 1, writing nothing; exits 2 where its
//! inputs don't read.
//!
//! A diagram with subcells, `def name():` (stick_format.md, "Subcells"), is
//! checked whole, its call tree among it, at the file's places, and each
//! call that would nest a subcell deeper than `--subcell-depth`, the
//! block's `subcell_depth`, is refused at it, naming the depth that the
//! block needs (`stick_frontend::beyond`). Then, with `--subcells=<dir>`
//! and `--source=<dir>`, it writes what the build's chain of each subcell
//! and of the block reads (decisions/routing.md, "A subcell's part is a cut
//! of its block's circuit, ..."), each scope from its derived source, the
//! scope printed apart (`stick_frontend::derived`), read again and resolved
//! there, a subcell's given the parts of those that it calls, so that its
//! bytes are the scope's alone: a line inserted elsewhere in the file, or a
//! note's edit, changes none. For each subcell of the call tree in the
//! variant, at its level k, 1 where the block's layout calls it and k + 1
//! where a subcell of level k does, in `<dir>/level_<k>/<def>/`:
//!
//! - `source.stk`, its derived source;
//! - `declarations.binpb` and `rows_statements.binpb`, its rows'
//!   declarations and statements, whose sources name the subcell and a
//!   line of its derived source, "compensation:4";
//! - `part.binpb`, its part, a binary `ledare.stick.Part`
//!   (model/part.proto);
//! - an empty `call.<callee>` for each subcell that it calls, whose files
//!   stand at the level below, which the build reads its inputs by, as a
//!   template sees the files' names and not their contents.
//!
//! The tree that it writes is whole: each callee's directory stands at the
//! level below its caller's, so that the build's templates, which fail
//! their whole expansion at a callee that isn't there, never meet one. A
//! level that no subcell reaches has no directory. The block's own
//! declarations and statements, `--output` and `--statements`, are then its
//! derived source's, which their sources and what is refused of it name as
//! the diagram where it is the diagram itself, byte for byte, and as
//! `layout` where it isn't, as in a diagram with subcells or a note,
//! decided before it is declared, so that nothing cites the file at a line
//! of the derived source's; and it is written under that name into the
//! directory `--source`, so that `stick_check` and `stick_expand`, which
//! name a derived source by its file, name it so too.
//! Each of the two directories holds nothing that the run doesn't write,
//! or the run is refused before it writes anything, exit 2: a run of
//! another text, whose own derived source has the other name or whose
//! layout calls other subcells, would leave files there that a step after
//! reads as this run's. The build gives each run new ones.
//! Without `--subcells`, a diagram with subcells is refused at each `def`:
//! the build doesn't draw subcells yet, and gives none.
//!
//! Usage:
//!
//! ```text
//! stick_declarations --diagram=<block>.stk --descriptors=<descriptor set>
//!     --message=<parameters message's full name> --pdks=gf180mcuD,sky130A
//!     --pdk-descriptors=<pdk.proto's descriptor set>
//!     --variant=<name>:<pdk>:<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb>
//!     --output=<declarations.binpb> --statements=<statements.binpb>
//!     [--subcell-depth=<levels>] [--subcells=<directory> --source=<directory>]
//!     [--allow-unpinned-ports]
//! ```
//!
//! The variant's files are what its block's targets write, as
//! `stick_check` reads them. `--subcell-depth` is the block's
//! `subcell_depth`, the levels of subcells that its build draws, 1 where it
//! is left out, where no subcell calls another. `--allow-unpinned-ports`,
//! which no build line gives, skips the block-level check that every
//! schematic port is pinned, for test harnesses that place rows alone
//! (`draw --placed`) or expand partial-layout fixtures.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use placement_rust_proto::ledare::rows::Declarations;
use statements_rust_proto::ledare::Statements;
use stick_frontend::{
    DescriptorPool, Diagnostic, Document, DynamicMessage, Facts, Part, Pdk, PdkLayers, Schema,
    Scope, Variant, beyond, derived, evaluate, read, read_resolved, resolve, switches,
};

struct Args {
    /// The block's `subcell_depth`: the levels of subcells that its build
    /// draws.
    depth: usize,
    diagram: String,
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: String,
    variant: [String; 6],
    output: String,
    statements: String,
    subcells: Option<PathBuf>,
    source: Option<PathBuf>,
    allow_unpinned_ports: bool,
}

fn args() -> Result<Args, String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut allow_unpinned_ports = false;
    for arg in std::env::args().skip(1) {
        if arg == "--allow-unpinned-ports" {
            allow_unpinned_ports = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        flags.insert(flag.to_string(), value.to_string());
    }
    let depth = match flags.remove("--subcell-depth").as_deref() {
        None => 1,
        Some(depth) => match depth.parse::<usize>() {
            Ok(depth) if depth >= 1 => depth,
            _ => {
                return Err(format!(
                    "--subcell-depth={depth}: not a number of levels, 1 or more, as a block's \
                     `subcell_depth` is"
                ));
            }
        },
    };
    let subcells = flags.remove("--subcells").map(PathBuf::from);
    let source = flags.remove("--source").map(PathBuf::from);
    if subcells.is_some() != source.is_some() {
        return Err("--subcells and --source are given together".to_string());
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
        depth,
        diagram: take("--diagram")?,
        descriptors: take("--descriptors")?,
        message: take("--message")?,
        pdks: take("--pdks")?.split(',').map(Pdk::new).collect(),
        pdk_descriptors: take("--pdk-descriptors")?,
        variant,
        output: take("--output")?,
        statements: take("--statements")?,
        subcells,
        source,
        allow_unpinned_ports,
    })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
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

/// A scope's declarations and statements, and the derived source that they
/// are of, where they are of one.
struct Declared {
    declarations: Declarations,
    statements: Statements,
    source: Option<String>,
}

/// What a subcell's chain reads: its level, its part, and its
/// declarations, statements and derived source.
struct Subcell {
    level: usize,
    part: Part,
    declared: Declared,
}

/// A diagnostic, with the name and the text that it is at.
type At = (Diagnostic, String, String);

/// The name of the block's own layout's derived source where it isn't the
/// diagram itself, as a subcell's is its def's name: a format's word, which
/// no subcell may take, and no file of the block's
/// (ledare/layout/stick/diagram.py's `ROOT`, which names its file alike).
const ROOT: &str = "layout";

/// What the block's own layout's derived source `own` is named in its
/// declarations' sources and in what is refused of it, decided before it is
/// declared: the diagram's own name, `name`, where it is the diagram's
/// `text` itself, byte for byte, as a diagram without subcells or a note
/// is, so that its lines are the file's; else `ROOT`, so that nothing cites
/// the file at a line of the derived source's.
fn root_name<'a>(name: &'a str, text: &str, own: &str) -> &'a str {
    if own == text { name } else { ROOT }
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
    let [variant, pdk, parameters, circuit, images, descriptor] = &args.variant;
    let mut values = DynamicMessage::new_by_name(pool.clone(), &args.message)
        .ok_or_else(|| format!("the descriptor set has no {}", args.message))?;
    values
        .merge_with_options(&read_file(parameters)?, &build_decode::options())
        .map_err(|e| format!("{parameters}: {e}"))?;
    let layers = PdkLayers::decode(&pdk_pool, &read_file(descriptor)?)
        .map_err(|e| format!("{descriptor}: {e}"))?;
    let mut facts = Facts::decode(&read_file(circuit)?, &read_file(images)?, layers)
        .map_err(|e| format!("{circuit}: {e}"))?;
    if args.allow_unpinned_ports {
        facts = facts.without_port_pin_check();
    }
    let label = format!("{variant} on {pdk}");
    let given = Given {
        schema: &schema,
        values: &values,
        pdk: Pdk::new(pdk),
        facts: &facts,
        depth: args.depth,
    };
    match given.found(name, &text, args.subcells.is_some(), args.source.is_some()) {
        Ok((declared, subcells)) => {
            // What each directory gets, the block's own derived source under
            // the name that its sources give it, refused before anything is
            // written where a directory holds anything else.
            let mut directories: Vec<(&Path, Files)> = Vec::new();
            if let (Some(directory), Some(own)) = (&args.source, &declared.source) {
                let file = PathBuf::from(root_name(name, &text, own));
                directories.push((directory, vec![(file, own.as_bytes().to_vec())]));
            }
            if let Some(directory) = &args.subcells {
                whole(&subcells, args.depth)?;
                directories.push((directory, subcell_files(&subcells)));
            }
            let mut stale = Vec::new();
            for (directory, files) in &directories {
                stale.extend(unwritten(directory, files)?);
            }
            if !stale.is_empty() {
                return Err(format!(
                    "{}: written by no step of this run, as a run of another text or diagram \
                     leaves, which a step after would read as this one's; give --source and \
                     --subcells directories that hold nothing else, as new ones don't",
                    stale
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            write_file(
                Path::new(&args.output),
                &declared.declarations.encode_to_vec(),
            )?;
            write_file(
                Path::new(&args.statements),
                &declared.statements.encode_to_vec(),
            )?;
            for (directory, files) in &directories {
                write_files(directory, files)?;
            }
            Ok(true)
        }
        Err(diagnostics) => {
            for (diagnostic, name, text) in diagnostics {
                let diagnostic: Diagnostic = diagnostic.in_variant(&label);
                print!("{}", diagnostic.render(&name, &text));
            }
            Ok(false)
        }
    }
}

/// What every scope of the diagram is read and resolved in: its schema,
/// the variant's parameters and PDK, and the block's facts there; and the
/// block's `subcell_depth`, which bounds its call tree's levels.
struct Given<'a> {
    schema: &'a Schema,
    values: &'a DynamicMessage,
    pdk: Pdk,
    facts: &'a Facts,
    depth: usize,
}

impl Given<'_> {
    /// The diagram `text`, the file `name`, in the variant: the block's
    /// declarations and statements, of the file itself where `source` is
    /// false, else of its own layout's derived source (`root_name`), and
    /// each subcell's of the call tree there, at its level; where
    /// `subcells`, the build's directory of them, isn't given, a diagram
    /// with subcells is refused, and so is a call deeper than the block's
    /// `subcell_depth`. Or each diagnostic of why it fails, at its place.
    fn found(
        &self,
        name: &str,
        text: &str,
        subcells: bool,
        source: bool,
    ) -> Result<(Declared, Vec<Subcell>), Vec<At>> {
        let at_file = |diagnostics: Vec<Diagnostic>| at(diagnostics, name, text);
        let document = read(text, self.schema).map_err(at_file)?;
        if !document.subcells.is_empty() && !subcells {
            return Err(at_file(not_drawn(&document)));
        }
        let deep = beyond(&document, self.depth);
        if !deep.is_empty() {
            return Err(at_file(deep));
        }
        let evaluated = evaluate(&document, self.values, self.pdk.clone()).map_err(at_file)?;
        let switches = switches(&document, self.values, self.pdk.clone());
        let resolved = resolve(&document, &switches, &evaluated, self.facts).map_err(at_file)?;
        if !source {
            // Today's build: the block's declarations of the file itself.
            let declared = declared(&resolved, name, text, None).map_err(at_file)?;
            return Ok((declared, Vec::new()));
        }
        let mut found = Vec::new();
        for subcell in &resolved.subcells {
            let source = derived(&document, Some(&subcell.name)).expect("a subcell of the file");
            // The parts of the subcells that it calls, as its chain is given
            // them, the level below its own.
            let callees: Vec<Part> = resolved
                .subcells
                .iter()
                .filter(|s| subcell.part.subcells.contains(&s.name))
                .map(|s| s.part.clone())
                .collect();
            let declared = self.derived_declared(
                &source,
                &subcell.name,
                Scope::Subcell(&subcell.part, &callees),
            )?;
            found.push(Subcell {
                level: subcell.level,
                part: subcell.part.clone(),
                declared,
            });
        }
        let parts: Vec<Part> = resolved
            .subcells
            .iter()
            .filter(|s| s.level == 1)
            .map(|s| s.part.clone())
            .collect();
        let own = derived(&document, None).expect("the block's own layout");
        // Keep the file and its source locations when only its SPDX notice
        // distinguishes it from its derived source.
        let has_spdx_notice = text.starts_with("# SPDX-FileCopyrightText: ")
            && matches!(document.file_comment.as_slice(), [_, license]
                if license.starts_with("SPDX-License-Identifier: "));
        let own = if has_spdx_notice && text.split_once("\n\n").is_some_and(|(_, body)| body == own)
        {
            text
        } else {
            &own
        };
        let declared =
            self.derived_declared(own, root_name(name, text, own), Scope::Block(&parts))?;
        Ok((declared, found))
    }

    /// The declarations and statements of the derived source `text` of the
    /// scope `scope`, named `name`, read again and resolved in the variant;
    /// or why it fails, at its places in `text`.
    fn derived_declared(&self, text: &str, name: &str, scope: Scope) -> Result<Declared, Vec<At>> {
        let at_text = |diagnostics: Vec<Diagnostic>| at(diagnostics, name, text);
        let variant = read_resolved(
            text,
            self.schema,
            self.values,
            self.pdk.clone(),
            self.facts,
            Some(scope),
        )
        .map_err(at_text)?;
        declared(&variant, name, text, Some(text.to_string())).map_err(at_text)
    }
}

/// `diagnostics`, each at `name`'s text `text`.
fn at(diagnostics: Vec<Diagnostic>, name: &str, text: &str) -> Vec<At> {
    diagnostics
        .into_iter()
        .map(|d| (d, name.to_string(), text.to_string()))
        .collect()
}

/// The declarations and statements of `variant`, a scope resolved from
/// `text`, named `name` in their sources, of the derived source `source`
/// where it is one; or what the rows' crate refuses of them.
fn declared(
    variant: &Variant,
    name: &str,
    text: &str,
    source: Option<String>,
) -> Result<Declared, Vec<Diagnostic>> {
    Ok(Declared {
        declarations: stick_expansion::declarations(variant, name, text)?,
        statements: Statements {
            statements: stick_expansion::statements::rows_statements(variant),
            ..Default::default()
        },
        source,
    })
}

/// The files that a run writes in a directory, by their paths in it, and
/// their bytes.
type Files = Vec<(PathBuf, Vec<u8>)>;

/// What the run writes in `--subcells`: each subcell's files under
/// `level_<k>/<def>/`, at its level k, of which a variant whose layout calls
/// no subcell has none. A callee's directory stands at the level below its
/// caller's, as the front end found the tree whole.
fn subcell_files(subcells: &[Subcell]) -> Files {
    let mut files = Vec::new();
    for subcell in subcells {
        let at = Path::new(&format!("level_{}", subcell.level)).join(&subcell.part.name);
        let declared = &subcell.declared;
        if let Some(text) = &declared.source {
            files.push((at.join("source.stk"), text.as_bytes().to_vec()));
        }
        files.push((
            at.join("declarations.binpb"),
            declared.declarations.encode_to_vec(),
        ));
        files.push((
            at.join("rows_statements.binpb"),
            declared.statements.encode_to_vec(),
        ));
        files.push((
            at.join("part.binpb"),
            subcell.part.message().encode_to_vec(),
        ));
        for callee in &subcell.part.subcells {
            files.push((at.join(format!("call.{callee}")), Vec::new()));
        }
    }
    files
}

/// Whether `subcells`, the call tree's in a variant, are a tree that the
/// build can expand, each level's template on the directories of the level
/// below (ledare/layout/layout.bzl, `_subcells_level`): each at a level
/// from 1 to `depth`, each once, and each subcell that one calls at the
/// level below its own, so that a marker never names a callee that isn't
/// there, which would fail the template's whole expansion. A tree that
/// isn't is a fault of Ledare's, which the run refuses before it writes.
fn whole(subcells: &[Subcell], depth: usize) -> Result<(), String> {
    let levels: BTreeMap<&str, usize> = subcells
        .iter()
        .map(|s| (s.part.name.as_str(), s.level))
        .collect();
    for subcell in subcells {
        let name = &subcell.part.name;
        if subcell.level == 0 || subcell.level > depth || levels[name.as_str()] != subcell.level {
            return Err(format!(
                "the subcell {name} stands at level {} of a build of {depth}, a fault of Ledare's",
                subcell.level
            ));
        }
        for callee in &subcell.part.subcells {
            if levels.get(callee.as_str()) != Some(&(subcell.level + 1)) {
                return Err(format!(
                    "the subcell {name} of level {} calls {callee}, which stands at no level \
                     below it, a fault of Ledare's",
                    subcell.level
                ));
            }
        }
    }
    Ok(())
}

/// What `directory` holds that `files`, by their paths in it, don't name,
/// nor the directories that hold them: each such path, which an earlier
/// run of another text or diagram leaves there, none where `directory`
/// isn't there yet.
fn unwritten(directory: &Path, files: &[(PathBuf, Vec<u8>)]) -> Result<Vec<PathBuf>, String> {
    let written: BTreeSet<&Path> = files
        .iter()
        .flat_map(|(path, _)| path.ancestors())
        .filter(|path| !path.as_os_str().is_empty())
        .collect();
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(at) = pending.pop() {
        let path = directory.join(&at);
        let entries = match std::fs::read_dir(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && at.as_os_str().is_empty() => {
                continue;
            }
            entries => entries.map_err(|e| format!("{}: {e}", path.display()))?,
        };
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
            let relative = at.join(entry.file_name());
            if !written.contains(relative.as_path()) {
                found.push(directory.join(&relative));
            } else if entry.path().is_dir() {
                pending.push(relative);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Writes `files`, by their paths in `directory`, which it makes, as the
/// directories that hold them.
fn write_files(directory: &Path, files: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|e| format!("{}: {e}", directory.display()))?;
    for (path, bytes) in files {
        let at = directory.join(path);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        write_file(&at, bytes)?;
    }
    Ok(())
}

/// Why a diagram with subcells isn't drawn by today's build, which gives no
/// directory for them: a diagnostic at each `def`.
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
