// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The host of procedural layouts (proposals/done/procedural_layouts.md, "The
//! crate and its program"): evaluates a layout script in one variant of its
//! block and writes what Stick's first three steps write of a diagram: the
//! rows' declarations, a binary `ledare.rows.Declarations`; the statements
//! that the rows draw by, the parameters' first, a binary
//! `ledare.Statements`; the rows placed, a binary `ledare.rows.Rows`; and
//! the `Expanded`, a binary `ledare.stick.Expanded`, and the outputs as
//! text (`describe`); and exits 0. Where the script fails, it writes
//! nothing, prints each error at its place on stdout and exits 1; where its
//! inputs don't read, it says so on stderr and exits 2.
//!
//! A script with subcells (procedural_layouts.md, "Subcells") is drawn in
//! three modes, as Stick's chain draws a diagram's
//! (decisions/routing.md, "A diagram's subcells are drawn by chains of
//! their own, ..."):
//!
//! 1. **the plan**, `--plan=<dir>`, which writes, in place of the outputs,
//!    each subcell's part and its calls at its level, as
//!    `stick_declarations --subcells` writes a diagram's,
//!    `<dir>/level_<k>/<subcell>/part.binpb` and an empty `call.<callee>` for
//!    each subcell that it places, which stands at the level below; given
//!    the block's `--subcell-depth`, 1 where it is left out, beyond which a
//!    placing is refused; and, given `--parts=<dir>`, level 1's parts
//!    apart there, at the same paths, as Stick's declarations step copies a
//!    diagram's (`--parts`), which the block's run and drawing read. It
//!    refuses a directory that holds anything before it writes, as a run of
//!    another text leaves, exit 2;
//! 2. **a subcell**, `--part=<part.binpb>`, the part that the plan wrote,
//!    with a `--callee=<part.binpb>|<cells.binpb>` for each subcell that it
//!    places, its part and the cells that its drawing drew, as
//!    `place_rows --part` is given them: its function's outputs, what a leaf
//!    writes;
//! 3. **the block**, `--subcells=<dir> --subcell-cells=<dir>`, the plan's
//!    `--parts` (or its directory), whose level 1 holds the parts of the
//!    subcells that the block's own layout places, and the directory of
//!    their cells,
//!    `<def>/cells.binpb`, as `place_rows --subcells --subcell-cells` reads
//!    them: `layout()`'s outputs. A missing directory is one of no
//!    subcells, as the build gives none for a level that no subcell reaches.
//!
//! Usage:
//!
//! ```text
//! script_layout --script=<layout.stk.star> --name=<the path that places name>
//!     --descriptors=<descriptor set> --parameters-text=<parameters.txtpb>
//!     --parameters=<parameters.binpb> --circuit=<schematic_circuit.binpb>
//!     --pdk-descriptor=<pdk descriptor.binpb> [--cells=<a child's cells.binpb> ...]
//!     [--subcell-depth=<levels>]
//!     ( --plan=<directory> [--parts=<directory>]
//!     | --declarations=<out> --rows-statements=<out> --rows=<out>
//!       --expanded=<out> --text=<out>
//!       [--part=<part.binpb> [--callee=<part.binpb>|<cells.binpb> ...]
//!        | --subcells=<directory> --subcell-cells=<directory>]
//!       [--allow-unpinned-ports] )
//! ```
//!
//! `--allow-unpinned-ports`, which no build line gives and which is refused
//! with `--plan` or `--part`, skips the block-level check that every port of
//! the module is exported, for test harnesses that place rows alone
//! (`draw --placed`).
//!
//! `--name`, `blocks/x/x.stk.star`, is the path that the script's places
//! and errors give. `--descriptors` is the descriptor set of the block's
//! protos, by which `--parameters` decodes, as the message that the head of
//! `--parameters-text` names (`# proto-message:`), as the build writes a
//! block's parameters. `--circuit` is the circuit from the block's
//! schematic, a binary `ledare.Package`, and `--pdk-descriptor` the PDK's
//! descriptor, binary. Each `--cells`, given once for each child, none for
//! a leaf, is a binary `ledare.Library`, the cells that a child's own layout
//! drew, which the script's rows of cells place, as Stick's rows step,
//! place_rows, is given them.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::{Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use child_cells::{Child, ChildBinding, Children};
use circuit_rust_proto::ledare::Package;
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use physical_interface_rust_proto::ledare::{ExpectedInterfaceIdentity, PhysicalInterface};
use placement_rust_proto::ledare::rows::Subcell;
use procedural_layout::{Diagnostic, Inputs, describe, plan, run};

/// The flags that every mode takes, each given once.
const INPUTS: &[&str] = &[
    "--script",
    "--name",
    "--descriptors",
    "--parameters-text",
    "--parameters",
    "--circuit",
    "--pdk-descriptor",
];

/// The outputs of a run that draws a cut, each given once, which the plan
/// takes none of.
const OUTPUTS: &[&str] = &[
    "--declarations",
    "--rows-statements",
    "--rows",
    "--expanded",
    "--text",
];

/// The flags that may be given, at most once each.
const OPTIONAL: &[&str] = &[
    "--subcell-depth",
    "--plan",
    "--parts",
    "--part",
    "--subcells",
    "--subcell-cells",
    "--schematic-bindings",
];

/// The flag given once for each child, in the order given.
const CELLS: &str = "--cells";

/// The flag given once for each subcell that a subcell places.
const CALLEE: &str = "--callee";

/// The flag given once for each child's binding, either
/// `legacy|<field>|<target_label>` (legacy child) or
/// `checked|<field>|<interface.binpb>|<expected_identity.binpb>|<target_label>`
/// (checked child), 1-to-1 with `--cells`. Keeping `target_label` last lets
/// diagnostic labels contain `|` unambiguously.
const CHILD_BINDING: &str = "--child-binding";

/// One parsed `--child-binding` entry.
struct ChildBindingFlag {
    field: String,
    target_label: String,
    interface_path: Option<String>,
    expected_identity_path: Option<String>,
}

/// Each flag's value, by its flag, every one of [`INPUTS`] once and each of
/// [`OUTPUTS`] once but for a plan; the values of [`CELLS`], in the order
/// given; and those of [`CALLEE`], each a part's path and its cells'.
struct Flags {
    given: BTreeMap<&'static str, String>,
    cells: Vec<String>,
    callees: Vec<(String, String, Option<String>)>,
    child_bindings: Vec<ChildBindingFlag>,
    allow_unpinned_ports: bool,
}

fn flags() -> Result<Flags, String> {
    let mut given = BTreeMap::new();
    let mut cells = Vec::new();
    let mut callees = Vec::new();
    let mut child_bindings = Vec::new();
    let mut allow_unpinned_ports = false;
    for arg in std::env::args().skip(1) {
        if arg == "--allow-unpinned-ports" {
            allow_unpinned_ports = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == CELLS {
            cells.push(value.to_string());
            continue;
        }
        if flag == CALLEE {
            let parts: Vec<&str> = value.split('|').collect();
            let parsed = match parts.as_slice() {
                [part, library] if !part.is_empty() && !library.is_empty() => {
                    Some(((*part).to_string(), (*library).to_string(), None))
                }
                [part, library, iface]
                    if !part.is_empty() && !library.is_empty() && !iface.is_empty() =>
                {
                    Some((
                        (*part).to_string(),
                        (*library).to_string(),
                        Some((*iface).to_string()),
                    ))
                }
                _ => None,
            };
            let Some(parsed) = parsed else {
                return Err(format!(
                    "{arg}: give a callee's part and its cells, --callee=<part>|<cells>"
                ));
            };
            callees.push(parsed);
            continue;
        }
        if flag == CHILD_BINDING {
            if let Some(rest) = value.strip_prefix("legacy|") {
                let parts: Vec<&str> = rest.splitn(2, '|').collect();
                if let [field, target] = parts.as_slice()
                    && !target.is_empty()
                {
                    child_bindings.push(ChildBindingFlag {
                        field: (*field).to_string(),
                        target_label: (*target).to_string(),
                        interface_path: None,
                        expected_identity_path: None,
                    });
                    continue;
                }
            } else if let Some(rest) = value.strip_prefix("checked|") {
                let parts: Vec<&str> = rest.splitn(4, '|').collect();
                if let [field, iface, expected, target] = parts.as_slice()
                    && !iface.is_empty()
                    && !expected.is_empty()
                    && !target.is_empty()
                {
                    child_bindings.push(ChildBindingFlag {
                        field: (*field).to_string(),
                        target_label: (*target).to_string(),
                        interface_path: Some((*iface).to_string()),
                        expected_identity_path: Some((*expected).to_string()),
                    });
                    continue;
                }
            }
            return Err(format!(
                "{arg}: give --child-binding=legacy|<field>|<target_label> or \
                 --child-binding=checked|<field>|<interface>|<expected_identity>|<target_label>"
            ));
        }
        let known = INPUTS.iter().chain(OUTPUTS).chain(OPTIONAL);
        let Some(known) = known.into_iter().find(|known| **known == flag) else {
            return Err(format!("{flag} is no flag of script_layout"));
        };
        if given.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some(missing) = INPUTS.iter().find(|flag| !given.contains_key(**flag)) {
        return Err(format!("{missing} is required"));
    }
    let has = |flag: &str| given.contains_key(flag);
    if has("--plan") {
        let other = OUTPUTS
            .iter()
            .chain(&["--part", "--subcells", "--subcell-cells"])
            .find(|flag| has(flag));
        if let Some(other) = other {
            return Err(format!(
                "--plan and {other}: the plan writes each subcell's part, and a run that draws a \
                 cut its outputs"
            ));
        }
        if !callees.is_empty() {
            return Err(
                "--plan and --callee: a subcell's callees are given to its own run".to_string(),
            );
        }
    } else if has("--parts") {
        return Err(
            "--parts without --plan: the plan writes level 1's parts apart, which the block's \
             run reads as --subcells"
                .to_string(),
        );
    } else if let Some(missing) = OUTPUTS.iter().find(|flag| !has(flag)) {
        return Err(format!("{missing} is required"));
    }
    if has("--part") && has("--subcells") {
        return Err(
            "--part and --subcells: a subcell's callees are given a --callee each, the block's \
             subcells by their directory"
                .to_string(),
        );
    }
    if has("--subcells") != has("--subcell-cells") {
        return Err("--subcells and --subcell-cells are given together".to_string());
    }
    if !callees.is_empty() && !has("--part") {
        return Err(
            "--callee without --part: a callee's part and cells are given to the subcell that \
             places it"
                .to_string(),
        );
    }
    if allow_unpinned_ports && (has("--plan") || has("--part")) {
        return Err(
            "--allow-unpinned-ports with --plan or --part: a subcell's cut ports are always checked"
                .to_string(),
        );
    }
    if !child_bindings.is_empty() && child_bindings.len() != cells.len() {
        return Err(format!(
            "--child-binding count ({}) must match --cells count ({})",
            child_bindings.len(),
            cells.len()
        ));
    }
    Ok(Flags {
        given,
        cells,
        callees,
        child_bindings,
        allow_unpinned_ports,
    })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// The message in the file `path` that the build wrote, to no limit of
/// buffa's (`build_decode`).
fn decoded<M: Message + Default>(path: &str) -> Result<M, String> {
    build_decode::decode(&read_file(path)?).map_err(|e| format!("{path}: {e}"))
}

fn text_of(path: &str) -> Result<String, String> {
    String::from_utf8(read_file(path)?).map_err(|e| format!("{path}: {e}"))
}

/// The subcell of `part` with the cells that its drawing drew, `cells`, and
/// optional checked `PhysicalInterface`, as the rows' placement's request
/// carries it (`PlaceRequest.subcells`).
fn subcell(part: Part, cells: Library, interface: Option<PhysicalInterface>) -> Subcell {
    Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(cells),
        interface: match interface {
            Some(iface) => MessageField::some(iface),
            None => MessageField::none(),
        },
        ..Default::default()
    }
}

fn optional_interface(path: &str) -> Result<Option<PhysicalInterface>, String> {
    let bytes = read_file(path)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    build_decode::decode(&bytes)
        .map(Some)
        .map_err(|e| format!("{path}: {e}"))
}

/// The subcells that the block's own layout places, of `directory`'s
/// `level_1/<def>/part.binpb`, each with its cells, `cells`'
/// `<def>/cells.binpb`, and optional `<def>/interface.binpb`; none where
/// `level_1` isn't there, as the build gives no directory for a level that no
/// subcell reaches. A part not named after its directory doesn't read.
fn level_one(directory: &str, cells: &str) -> Result<Vec<Subcell>, String> {
    let level = Path::new(directory).join("level_1");
    let entries = match std::fs::read_dir(&level) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", level.display())),
    };
    let mut found = Vec::new();
    for entry in entries {
        let at = entry
            .map_err(|e| format!("{}: {e}", level.display()))?
            .path();
        let name = at
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let part: Part = decoded(&at.join("part.binpb").to_string_lossy())?;
        if part.name != name {
            return Err(format!(
                "{}: the part of {:?}, in {name}'s directory",
                at.display(),
                part.name
            ));
        }
        let cell_dir = Path::new(cells).join(&name);
        let library = decoded(&cell_dir.join("cells.binpb").to_string_lossy())?;
        let iface_path = cell_dir.join("interface.binpb");
        let interface = if iface_path.is_file() {
            optional_interface(&iface_path.to_string_lossy())?
        } else {
            None
        };
        found.push(subcell(part, library, interface));
    }
    Ok(found)
}

/// Refuses `directory`, the value of `flag`, where it holds anything
/// already, as a run of another text leaves, which a step after would read
/// as this run's.
fn refuse_written(flag: &str, directory: &str) -> Result<(), String> {
    if let Ok(mut entries) = std::fs::read_dir(directory)
        && entries.next().is_some()
    {
        return Err(format!(
            "{directory}: holds files that this run doesn't write, as a run of another text \
             leaves, which a step after would read as this one's; give a {flag} directory that \
             holds nothing, as a new one doesn't"
        ));
    }
    Ok(())
}

/// Writes the plan's files into `directory`, which it makes, once
/// [`refuse_written`] has passed it.
fn write_plan(directory: &str, files: &[(std::path::PathBuf, Vec<u8>)]) -> Result<(), String> {
    let root = Path::new(directory);
    std::fs::create_dir_all(root).map_err(|e| format!("{directory}: {e}"))?;
    for (path, bytes) in files {
        let at = root.join(path);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&at, bytes).map_err(|e| format!("{}: {e}", at.display()))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match main_run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("script_layout: {error}");
            ExitCode::from(2)
        }
    }
}

fn main_run() -> Result<bool, String> {
    let Flags {
        given,
        cells,
        callees,
        child_bindings,
        allow_unpinned_ports,
    } = flags()?;
    let bindings: Option<SchematicBindings> = given
        .get("--schematic-bindings")
        .map(|path| decoded(path))
        .transpose()?;
    let flag = |name: &str| given.get(name).map(String::as_str).unwrap_or_default();
    let text_path = flag("--parameters-text");
    let message = stated_parameters::message_of(&text_of(text_path)?, text_path)?;
    let descriptors = flag("--descriptors");
    let pool = Arc::new(
        DescriptorPool::decode_with_options(&read_file(descriptors)?, &build_decode::options())
            .map_err(|e| format!("{descriptors}: {e}"))?,
    );
    let mut parameters = DynamicMessage::new_by_name(pool, &message)
        .ok_or_else(|| format!("{descriptors}: the descriptor set has no {message}"))?;
    let path = flag("--parameters");
    parameters
        .merge_with_options(&read_file(path)?, &build_decode::options())
        .map_err(|e| format!("{path}: {e}"))?;
    let package: Package = decoded(flag("--circuit"))?;
    let pdk_desc_path = flag("--pdk-descriptor");
    let pdk_desc_bytes = read_file(pdk_desc_path)?;
    let pdk: Pdk =
        build_decode::decode(&pdk_desc_bytes).map_err(|e| format!("{pdk_desc_path}: {e}"))?;
    let pdk_name = pdk.name.clone();
    let text = text_of(flag("--script"))?;
    let name = flag("--name");
    let raw_cells = cells
        .iter()
        .map(|path| {
            let bytes = read_file(path)?;
            let lib: Library = build_decode::decode(&bytes).map_err(|e| format!("{path}: {e}"))?;
            Ok((path.clone(), bytes, lib))
        })
        .collect::<Result<Vec<(String, Vec<u8>, Library)>, String>>()?;
    let cell_libs: Vec<Library> = raw_cells.iter().map(|(_, _, lib)| lib.clone()).collect();
    let children: Option<Children> = if !child_bindings.is_empty() {
        let mut entries = Vec::with_capacity(raw_cells.len());
        for ((path, bytes, lib), spec) in raw_cells.into_iter().zip(child_bindings) {
            let label = if spec.target_label.is_empty() {
                path
            } else {
                format!("{}'s layout", spec.target_label)
            };
            if spec.field.is_empty()
                && spec.interface_path.is_none()
                && spec.expected_identity_path.is_none()
            {
                entries.push(Child::new(lib, bytes, label));
                continue;
            }
            let interface: Option<PhysicalInterface> =
                spec.interface_path.as_deref().map(decoded).transpose()?;
            let expected: Option<ExpectedInterfaceIdentity> = spec
                .expected_identity_path
                .as_deref()
                .map(decoded)
                .transpose()?;
            entries.push(Child::with_binding(
                lib,
                bytes,
                label,
                ChildBinding {
                    field: spec.field,
                    target_label: spec.target_label,
                    interface,
                    expected,
                },
            ));
        }
        Some(Children::new(entries))
    } else {
        None
    };
    let depth = match given.get("--subcell-depth") {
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
    let mut inputs = Inputs::new(name, text, parameters, package, pdk)?
        .with_cells(cell_libs)
        .with_depth(depth);
    if let Some(bindings) = bindings {
        inputs = inputs.with_bindings(bindings);
    }
    if let Some(mut children) = children {
        let pdk_rules_digest =
            physical_interface::validate_pdk_descriptor(&pdk_desc_bytes, &pdk_name)
                .map_err(|e| format!("{pdk_desc_path}: {e}"))?;
        children.set_pdk_rules_digest(pdk_rules_digest);
        inputs = inputs.with_children(children);
    }
    if allow_unpinned_ports {
        inputs = inputs.without_port_pin_check();
    }
    if let Some(part) = given.get("--part") {
        let part: Part = decoded(part)?;
        let mut placed = Vec::new();
        for (callee, library, iface) in &callees {
            let interface = match iface {
                Some(path) => optional_interface(path)?,
                None => None,
            };
            placed.push(subcell(decoded(callee)?, decoded(library)?, interface));
        }
        let mut names: Vec<String> = (placed.iter())
            .filter_map(|s| s.part.as_option().map(|p| p.name.clone()))
            .collect();
        names.sort();
        if names != part.subcells {
            return Err(format!(
                "the subcell {} places {:?}, whose parts and cells are given a --callee each, \
                 but those given are of {names:?}",
                part.name, part.subcells
            ));
        }
        inputs = inputs.of_subcell(part).with_subcells(placed);
    } else if let (Some(directory), Some(cells)) =
        (given.get("--subcells"), given.get("--subcell-cells"))
    {
        inputs = inputs.with_subcells(level_one(directory, cells)?);
    }
    let failed = |diagnostics: Vec<Diagnostic>| {
        for diagnostic in diagnostics {
            print!("{}", diagnostic.render(name, inputs.text()));
        }
        Ok(false)
    };
    if let Some(directory) = given.get("--plan") {
        return match plan(&inputs) {
            Ok(planned) => {
                // Both refused before either is written.
                let parts = given.get("--parts");
                refuse_written("--plan", directory)?;
                if let Some(parts) = parts {
                    refuse_written("--parts", parts)?;
                }
                write_plan(directory, &planned.files())?;
                if let Some(parts) = parts {
                    write_plan(parts, &planned.parts())?;
                }
                Ok(true)
            }
            Err(diagnostics) => failed(diagnostics),
        };
    }
    match run(&inputs) {
        Ok(outputs) => {
            let file = name.rsplit('/').next().unwrap_or(name);
            let written = [
                ("--declarations", outputs.declarations.encode_to_vec()),
                ("--rows-statements", outputs.statements.encode_to_vec()),
                ("--rows", outputs.rows.encode_to_vec()),
                ("--expanded", outputs.expanded.encode_to_vec()),
                (
                    "--text",
                    describe(&outputs, file, inputs.text()).into_bytes(),
                ),
            ];
            for (output, bytes) in written {
                let path = flag(output);
                std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))?;
            }
            Ok(true)
        }
        Err(diagnostics) => failed(diagnostics),
    }
}
