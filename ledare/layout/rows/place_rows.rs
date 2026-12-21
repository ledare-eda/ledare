// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Places the rows of a stick diagram in one variant of its block, Stick's
//! rows step (proposals/done/procedural_layouts.md, "2c: Stick's rows step";
//! decisions/routing.md, "A block's stick diagram is drawn by a
//! chain of build actions, ..."): reads the rows' declarations and the
//! statements that the rows draw by, which `stick_declarations` wrote, the
//! variant's parameters, decoded by the descriptors of its block's protos,
//! its schematic's circuit and its PDK's descriptor, and writes the rows
//! placed, a binary `ledare.rows.Rows` (rows/placed.proto), which
//! `stick_expand` and the drawing step read.
//!
//! It places them as the drawing step places them again in a `Layout`
//! (ledare/layout/draw/draw_rows.rs), with no Python: of the
//! parameters it refuses single cuts, which a block on a diagram states in
//! the diagram, and pins stated in two fields, each in the Python place's
//! words; it states their matched devices' least enclosures before the
//! diagram's statements, each stating checked as `Layout.state` checks it
//! (`statements::state_problem`) on a layout of nothing drawn yet, so that
//! what it refuses of them stands at this step; it derives the placement's request from them
//! (`rows_inputs::request`), places the rows (`rows::messages::place`) and
//! checks their pairs against the schematic's symmetry
//! (`rows_inputs::check_pairs`), each refusal in the words of the step that
//! it replaced.
//!
//! Usage:
//!
//! ```text
//! place_rows --block=<label> --pdk=<pdk> --diagram=<block>.stk
//!     --descriptors=<the protos of the block's code>
//!     --parameters-text=<the built parameters> --parameters=<in binary>
//!     --circuit=<the schematic's circuit> --pdk-descriptor=<the PDK's, binary>
//!     --declarations=<declarations.binpb> --statements=<statements.binpb>
//!     [--cells=<a child's cells.binpb> ...] --output=<rows.binpb>
//!     [--part=<part.binpb> [--callee=<part.binpb>|<cells.binpb> ...]
//!      | --subcells=<directory> --subcell-cells=<directory>]
//!     [--request=<request.binpb>]
//! ```
//!
//! Each `--cells`, given once for each child, none for a leaf, is a binary
//! `ledare.Library`, the cells that a child's own layout drew, which the
//! diagram's rows of cells place (rows/instances.rs); the request carries
//! them, and the modules that the circuit's instances name, as it carries
//! the rest (`PlaceRequest.cells`, `modules`).
//!
//! A diagram with subcells (stick_format.md, "Subcells") has its rows
//! placed per scope, each of the declarations that `stick_declarations`
//! wrote of the scope's derived source. `--part=<part.binpb>`, a subcell's
//! part, places that subcell's own rows: of the block's whole circuit, as
//! its part is a cut of it, not a circuit, their pairs checked against
//! the whole circuit's symmetry; but not of the block's stated pins, which
//! are the block's, its subcells' pins being the nets that cross their
//! cuts; and a refusal names the subcell. A subcell that calls subcells
//! of its own, a level below its own (stick_format.md, "Its depth"), is
//! given each, `--callee=<part.binpb>|<cells.binpb>`, its part, as
//! `stick_declarations` wrote it (`level_<k>/<def>/part.binpb`), and the
//! cells that its drawing drew, each that its part names and no other,
//! which its rows of cells place as the block's place its own.
//! `--subcells=<dir>`, the directory that `stick_declarations` wrote,
//! places the block's own rows, whose rows of cells place each subcell of
//! `<dir>/level_1/<def>/`, its part in `part.binpb`, as the cells that its
//! drawing drew, `--subcell-cells`' `<def>/cells.binpb`. Either way the
//! request carries each, sorted by name (`PlaceRequest.subcells`), and the
//! rows' pairs are checked among them (`rows_inputs::check_pairs_among`).
//! A directory without `level_1` holds none, as the build gives none for a
//! level that no subcell reaches. `--request` writes the request that the
//! step placed, in binary, which a test holds the drawing step's to, byte
//! for byte.
//!
//! The diagram is named, never read: its name is in what a refusal says.
//! The parameters' message is the one that the head of their text names
//! (`# proto-message:`), as the build writes it. Where the rows can't be
//! placed, it prints why, saying which block's layout on which process
//! fails, and exits 1, writing nothing; it exits 2 where its inputs don't
//! read.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use buffa::Message;
use part_rust_proto::ledare::stick::Part;
use rows_placing::{Failed, Form, Placement};
use rows_step::{Called, ChildBindingSpec, Named, Source};

/// The flags that the step reads once each, each required.
const FLAGS: [&str; 11] = [
    "--block",
    "--pdk",
    "--diagram",
    "--descriptors",
    "--parameters-text",
    "--parameters",
    "--circuit",
    "--pdk-descriptor",
    "--declarations",
    "--statements",
    "--output",
];

/// The flag that the step reads once for each child, none for a leaf.
const CELLS: &str = "--cells";

/// The flag that the step reads once for each subcell that a subcell
/// calls, `<part.binpb>|<cells.binpb>`, none where it calls none.
const CALLEE: &str = "--callee";

/// The flag that the step reads once for each child's binding, either
/// `legacy|<field>|<target_label>` (legacy child) or
/// `checked|<field>|<interface.binpb>|<expected_identity.binpb>|<target_label>`
/// (checked child), 1-to-1 with `--cells`. Keeping `target_label` last lets
/// diagnostic labels contain `|` unambiguously.
const CHILD_BINDING: &str = "--child-binding";

/// The flags that the step reads once each where they are given: a
/// subcell's part, or the subcells of the block and their cells, schematic
/// instance bindings, and where to write the request.
const OPTIONAL: [&str; 5] = [
    "--part",
    "--subcells",
    "--subcell-cells",
    "--request",
    "--schematic-bindings",
];

fn main() -> ExitCode {
    let Flags {
        flags,
        cells,
        callees,
        child_bindings,
    } = match flags(std::env::args().skip(1)) {
        Ok(found) => found,
        Err(error) => {
            eprintln!("place_rows: {error}");
            return ExitCode::from(2);
        }
    };
    let files = Files {
        flags: &flags,
        cells: &cells,
        callees: &callees,
        child_bindings: &child_bindings,
    };
    let failed = match rows_step::placed(&files)
        .map_err(rows_step::Failure::failed)
        .and_then(|placed| written(&flags, &placed))
    {
        Ok(()) => return ExitCode::SUCCESS,
        Err(failed) => failed,
    };
    if let Some(words) = failed.refusal() {
        let subcell = flags
            .get("--part")
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| build_decode::decode::<Part>(&bytes).ok())
            .map(|part| part.name);
        eprintln!("{}", refusal(&flags, subcell.as_deref(), &words));
        return ExitCode::FAILURE;
    }
    match failed {
        Failed::Raised(class, words) => eprintln!("place_rows: {class}: {words}"),
        Failed::Unreadable(error) => eprintln!("place_rows: {error}"),
        _ => {}
    }
    ExitCode::from(2)
}

/// The rows `placed` written where `flags` say: the rows (`--output`), and
/// the request that placed them (`--request`), where given.
fn written(flags: &BTreeMap<String, String>, placed: &Placement) -> Result<(), Failed> {
    let output = flags
        .get("--output")
        .map(String::as_str)
        .unwrap_or_default();
    std::fs::write(output, rows_step::rows(placed))
        .map_err(|e| Failed::Unreadable(format!("{output}: {e}")))?;
    if let Some(path) = flags.get("--request") {
        std::fs::write(path, placed.request.encode_to_vec())
            .map_err(|e| Failed::Unreadable(format!("{path}: {e}")))?;
    }
    Ok(())
}

/// One parsed `--child-binding` CLI entry.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ChildBindingFlag {
    pub field: String,
    pub target_label: String,
    pub interface_path: Option<String>,
    pub expected_identity_path: Option<String>,
}

/// The flags that the step reads ([`flags`]).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Flags {
    /// Each of [`FLAGS`] and of [`OPTIONAL`] given, by its flag.
    pub flags: BTreeMap<String, String>,
    /// The values of [`CELLS`], in the order given.
    pub cells: Vec<String>,
    /// The values of [`CALLEE`], each a part's path, its cells', and optional
    /// private interface path, in the order given.
    pub callees: Vec<(String, String, Option<String>)>,
    /// The values of [`CHILD_BINDING`], 1-to-1 with `cells` when non-empty.
    pub child_bindings: Vec<ChildBindingFlag>,
}

/// Each flag's value, `--flag=value`, by its flag: every one of [`FLAGS`],
/// once, those of [`OPTIONAL`] given at most once, `--part` without
/// `--subcells`, as a subcell's callees are given apart, and
/// `--subcell-cells` with it, and no other; the values of [`CELLS`], in the
/// order given; and those of [`CALLEE`], each `<part>|<cells>`, only with
/// `--part`.
pub(crate) fn flags(args: impl IntoIterator<Item = String>) -> Result<Flags, String> {
    let mut found = BTreeMap::new();
    let mut cells = Vec::new();
    let mut callees = Vec::new();
    let mut child_bindings = Vec::new();
    for arg in args {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == CELLS {
            cells.push(value.to_string());
            continue;
        }
        if flag == CALLEE {
            let parts: Vec<&str> = value.split('|').collect();
            match parts.as_slice() {
                [part, cells] if !part.is_empty() && !cells.is_empty() => {
                    callees.push(((*part).to_string(), (*cells).to_string(), None));
                }
                [part, cells, iface]
                    if !part.is_empty() && !cells.is_empty() && !iface.is_empty() =>
                {
                    callees.push((
                        (*part).to_string(),
                        (*cells).to_string(),
                        Some((*iface).to_string()),
                    ));
                }
                _ => {
                    return Err(format!(
                        "{arg}: give a callee's part and its cells, --callee=<part>|<cells> or \
                         --callee=<part>|<cells>|<interface>"
                    ));
                }
            }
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
        if !FLAGS.contains(&flag) && !OPTIONAL.contains(&flag) {
            return Err(format!("{flag} is no flag of place_rows"));
        }
        if found.insert(flag.to_string(), value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some(missing) = FLAGS.iter().find(|f| !found.contains_key(**f)) {
        return Err(format!("{missing} is required"));
    }
    if found.contains_key("--part") && found.contains_key("--subcells") {
        return Err(
            "--part and --subcells: a subcell's callees are given a --callee each, the block's \
             subcells by their directory"
                .to_string(),
        );
    }
    if found.contains_key("--subcells") != found.contains_key("--subcell-cells") {
        return Err("--subcells and --subcell-cells are given together".to_string());
    }
    if !callees.is_empty() && !found.contains_key("--part") {
        return Err(
            "--callee without --part: a callee's part and cells are given to the subcell that \
             calls it"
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
        flags: found,
        cells,
        callees,
        child_bindings,
    })
}

/// What the step prints where it refuses, as the Python step printed it:
/// which block's layout on which process can't be drawn from which
/// diagram, at which step, and why; where the step places the rows of the
/// block's subcell `subcell`, that subcell by its def's name, as the
/// drawing step names it (stick/stick_failures.rs, `banner`),
/// never the diagram's file, whose lines its declarations' sources aren't
/// (decisions/routing.md, "A step of a diagram's build names the
/// diagram's file only at its own lines: ...").
pub(crate) fn refusal(
    flags: &BTreeMap<String, String>,
    subcell: Option<&str>,
    words: &str,
) -> String {
    let flag = |name: &str| flags.get(name).map(String::as_str).unwrap_or_default();
    let diagram = flag("--diagram");
    let name = diagram.rsplit('/').next().unwrap_or(diagram);
    let from = match subcell {
        Some(subcell) => format!("its stick diagram's subcell {subcell}"),
        None => format!("its stick diagram, {name}"),
    };
    format!(
        "The layout of {} on {} can't be drawn from {from} (step rows): nothing that reads \
         the layout can be built until it can.\n{words}",
        flag("--block"),
        flag("--pdk"),
    )
}

/// The step's inputs, the files that its flags name (`Source`): each read
/// in its turn, what doesn't read named by its path, as given.
struct Files<'a> {
    flags: &'a BTreeMap<String, String>,
    cells: &'a [String],
    callees: &'a [(String, String, Option<String>)],
    child_bindings: &'a [ChildBindingFlag],
}

impl Files<'_> {
    fn flag(&self, name: &str) -> &str {
        self.flags.get(name).map(String::as_str).unwrap_or_default()
    }
}

impl Source for Files<'_> {
    fn form(&self) -> Form {
        Form::Diagram
    }

    fn block(&self) -> &str {
        self.flag("--block")
    }

    fn parameters_text(&self) -> Result<Named, Failed> {
        read(self.flag("--parameters-text"))
    }

    fn descriptors(&self) -> Result<Named, Failed> {
        read(self.flag("--descriptors"))
    }

    fn parameters(&self) -> Result<Named, Failed> {
        read(self.flag("--parameters"))
    }

    fn cells(&self) -> Box<dyn Iterator<Item = Result<Named, Failed>> + '_> {
        Box::new(self.cells.iter().map(|path| read(path)))
    }

    fn part(&self) -> Result<Option<Named>, Failed> {
        self.flags.get("--part").map(|path| read(path)).transpose()
    }

    /// The block's subcells of the directory that `stick_declarations`
    /// wrote (`--subcells`), each of `level_1/<def>/`, its part
    /// (`part.binpb`), with the cells that its own drawing drew,
    /// `--subcell-cells`' `<def>/cells.binpb`: none where `level_1` isn't
    /// there, as the build gives no directory for a level that no subcell
    /// reaches. Or a subcell's callees, a `--callee` each. Each read as the
    /// step comes to it, in the directory's order.
    fn subcells(&self) -> Box<dyn Iterator<Item = Result<Called, Failed>> + '_> {
        let (Some(directory), Some(cells)) = (
            self.flags.get("--subcells"),
            self.flags.get("--subcell-cells"),
        ) else {
            return Box::new(self.callees.iter().map(|(part, cells, iface)| {
                Ok(Called {
                    at: None,
                    part: read(part),
                    cells: read(cells),
                    interface: iface.as_deref().map(read),
                })
            }));
        };
        let level = Path::new(directory).join("level_1");
        let unreadable =
            |path: &Path, e: std::io::Error| Failed::Unreadable(format!("{}: {e}", path.display()));
        let entries = match std::fs::read_dir(&level) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Box::new(std::iter::empty());
            }
            Err(e) => return Box::new(std::iter::once(Err(unreadable(&level, e)))),
        };
        let cells = Path::new(cells);
        Box::new(entries.map(move |entry| {
            let at = entry.map_err(|e| unreadable(&level, e))?.path();
            let name = at
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let iface_path = cells.join(&name).join("interface.binpb");
            let interface = iface_path
                .exists()
                .then(|| read(&iface_path.to_string_lossy()));
            Ok(Called {
                part: read(&at.join("part.binpb").to_string_lossy()),
                cells: read(&cells.join(&name).join("cells.binpb").to_string_lossy()),
                interface,
                at: Some((at.display().to_string(), name)),
            })
        }))
    }

    fn circuit(&self) -> Result<Named, Failed> {
        read(self.flag("--circuit"))
    }

    fn bindings(&self) -> Result<Option<Named>, Failed> {
        self.flags
            .get("--schematic-bindings")
            .map(|path| read(path))
            .transpose()
    }

    fn child_bindings(&self) -> Box<dyn Iterator<Item = Result<ChildBindingSpec, Failed>> + '_> {
        Box::new(self.child_bindings.iter().map(|spec| {
            Ok(ChildBindingSpec {
                field: spec.field.clone(),
                target_label: spec.target_label.clone(),
                interface: spec.interface_path.as_deref().map(read),
                expected_identity: spec.expected_identity_path.as_deref().map(read),
            })
        }))
    }

    fn pdk_descriptor(&self) -> Result<Named, Failed> {
        read(self.flag("--pdk-descriptor"))
    }

    fn declarations(&self) -> Result<Named, Failed> {
        read(self.flag("--declarations"))
    }

    fn statements(&self) -> Result<Named, Failed> {
        read(self.flag("--statements"))
    }
}

/// The bytes of the file at `path`, named by it.
fn read(path: &str) -> Result<Named, Failed> {
    let bytes = std::fs::read(path).map_err(|e| Failed::Unreadable(format!("{path}: {e}")))?;
    Ok(Named {
        name: path.to_string(),
        bytes,
    })
}

#[cfg(test)]
#[path = "place_rows_tests.rs"]
mod tests;
