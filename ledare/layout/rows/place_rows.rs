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
//! (ledare/layout/stick/diagram.py, `place`), with no Python: of the
//! parameters it refuses single cuts, which a block on a diagram states in
//! the diagram, and pins stated in two fields, each in `diagram.place`'s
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
use std::sync::Arc;

use buffa::{Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows as message;
use python_format::repr;
use rows_placing::{Carried, Failed, Form, Inputs, placement};
use stated_parameters::message_of;
use tech::Tech;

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

/// The flags that the step reads once each where they are given: a
/// subcell's part, or the subcells of the block and their cells, and where
/// to write the request.
const OPTIONAL: [&str; 4] = ["--part", "--subcells", "--subcell-cells", "--request"];

fn main() -> ExitCode {
    let Flags {
        flags,
        cells,
        callees,
    } = match flags(std::env::args().skip(1)) {
        Ok(found) => found,
        Err(error) => {
            eprintln!("place_rows: {error}");
            return ExitCode::from(2);
        }
    };
    match run(&flags, &cells, &callees) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failed::Refused(words)) => {
            let subcell = flags
                .get("--part")
                .and_then(|path| decoded::<Part>(path).ok())
                .map(|part| part.name);
            eprintln!("{}", refusal(&flags, subcell.as_deref(), &words));
            ExitCode::FAILURE
        }
        Err(Failed::Unreadable(error)) => {
            eprintln!("place_rows: {error}");
            ExitCode::from(2)
        }
        Err(Failed::Raised(class, words)) => {
            eprintln!("place_rows: {class}: {words}");
            ExitCode::from(2)
        }
    }
}

/// The flags that the step reads ([`flags`]).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Flags {
    /// Each of [`FLAGS`] and of [`OPTIONAL`] given, by its flag.
    pub flags: BTreeMap<String, String>,
    /// The values of [`CELLS`], in the order given.
    pub cells: Vec<String>,
    /// The values of [`CALLEE`], each a part's path and its cells', in the
    /// order given.
    pub callees: Vec<(String, String)>,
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
    for arg in args {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == CELLS {
            cells.push(value.to_string());
            continue;
        }
        if flag == CALLEE {
            let Some((part, cells)) = value
                .split_once('|')
                .filter(|(p, c)| !p.is_empty() && !c.is_empty())
            else {
                return Err(format!(
                    "{arg}: give a callee's part and its cells, --callee=<part>|<cells>"
                ));
            };
            callees.push((part.to_string(), cells.to_string()));
            continue;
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
    Ok(Flags {
        flags: found,
        cells,
        callees,
    })
}

/// What the step prints where it refuses, as the Python step printed it:
/// which block's layout on which process can't be drawn from which
/// diagram, at which step, and why; where the step places the rows of the
/// block's subcell `subcell`, that subcell by its def's name, as the
/// drawing step names it (ledare/layout/stick/stick_layout.py, `main`),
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

fn read(path: &str) -> Result<Vec<u8>, Failed> {
    std::fs::read(path).map_err(|e| Failed::Unreadable(format!("{path}: {e}")))
}

fn decoded<M: Message + Default>(path: &str) -> Result<M, Failed> {
    M::decode_from_slice(&read(path)?).map_err(|e| Failed::Unreadable(format!("{path}: {e}")))
}

/// Reads the inputs that `flags`, `cells` and `callees` name, places the
/// rows and writes them.
fn run(
    flags: &BTreeMap<String, String>,
    cells: &[String],
    callees: &[(String, String)],
) -> Result<(), Failed> {
    let flag = |name: &str| flags.get(name).map(String::as_str).unwrap_or_default();
    let text_path = flag("--parameters-text");
    let text = String::from_utf8(read(text_path)?)
        .map_err(|e| Failed::Unreadable(format!("{text_path}: {e}")))?;
    let message = message_of(&text, text_path).map_err(Failed::Refused)?;
    let descriptors = flag("--descriptors");
    let pool = DescriptorPool::decode(&read(descriptors)?)
        .map_err(|e| Failed::Unreadable(format!("{descriptors}: {e}")))?;
    let Some(mut found) = DynamicMessage::new_by_name(Arc::new(pool), &message) else {
        return Err(Failed::Refused(format!(
            "{descriptors} has no message {message}"
        )));
    };
    let parameters_path = flag("--parameters");
    found
        .merge(&read(parameters_path)?)
        .map_err(|e| Failed::Unreadable(format!("{parameters_path}: {e}")))?;
    let cells: Vec<Library> = cells
        .iter()
        .map(|path| decoded(path))
        .collect::<Result<_, _>>()?;
    let part: Option<Part> = flags.get("--part").map(|p| decoded(p)).transpose()?;
    // The subcells' parts and cells, which the placement places as the
    // declarations say, refusing a paired subcell turned a quarter
    // (`instances::PAIRED_TURN`).
    let subcells = match (flags.get("--subcells"), flags.get("--subcell-cells"), &part) {
        (Some(directory), Some(cells), _) => subcells_of(Path::new(directory), Path::new(cells))?,
        (_, _, Some(part)) => callees_of(part, callees)?,
        _ => Vec::new(),
    };
    let package = decoded(flag("--circuit"))?;
    let rules: Pdk = decoded(flag("--pdk-descriptor"))?;
    let tech =
        Tech::new(rules).map_err(|e| Failed::Unreadable(format!("the PDK's rules: {e:?}")))?;
    let placed = placement(
        &Inputs {
            block: flag("--block"),
            parameters: &found,
            package: &package,
            tech: &tech,
            declarations: &decoded(flag("--declarations"))?,
            statements: &decoded(flag("--statements"))?,
            part: part.as_ref(),
            form: Form::Diagram,
        },
        Carried {
            cells,
            modules: true,
            subcells,
        },
    )?;
    let output = flag("--output");
    let rows = placed
        .placed
        .rows
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    std::fs::write(output, rows).map_err(|e| Failed::Unreadable(format!("{output}: {e}")))?;
    if let Some(path) = flags.get("--request") {
        std::fs::write(path, placed.request.encode_to_vec())
            .map_err(|e| Failed::Unreadable(format!("{path}: {e}")))?;
    }
    Ok(())
}

/// The subcells that `stick_declarations` wrote in `directory`, each of
/// `level_1/<def>/`, its part (`part.binpb`), with the cells that its own
/// drawing drew, `cells`' `<def>/cells.binpb`, sorted by name, as the
/// request carries them (`PlaceRequest.subcells`); none where `level_1`
/// isn't there, as the build gives no directory for a level that no
/// subcell reaches, but every subcell that it holds with its cells, and its
/// part named after its directory.
fn subcells_of(directory: &Path, cells: &Path) -> Result<Vec<message::Subcell>, Failed> {
    let level = directory.join("level_1");
    let unreadable =
        |path: &Path, e: std::io::Error| Failed::Unreadable(format!("{}: {e}", path.display()));
    let entries = match std::fs::read_dir(&level) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(unreadable(&level, e)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let at = entry.map_err(|e| unreadable(&level, e))?.path();
        let name = at
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let part: Part = decoded(&at.join("part.binpb").to_string_lossy())?;
        if part.name != name {
            return Err(Failed::Unreadable(format!(
                "{}: the part of {}, in {name}'s directory",
                at.display(),
                repr(&part.name)
            )));
        }
        let library: Library = decoded(&cells.join(&name).join("cells.binpb").to_string_lossy())?;
        found.push(message::Subcell {
            part: MessageField::some(part),
            cells: MessageField::some(library),
            ..Default::default()
        });
    }
    found.sort_by(|a, b| {
        let name = |s: &message::Subcell| s.part.as_option().map(|p| p.name.clone());
        name(a).cmp(&name(b))
    });
    Ok(found)
}

/// The subcells that the subcell of `part` calls, `callees`, each its
/// part's path and its cells', as `--callee` gives them, sorted by name, as
/// the request carries them (`PlaceRequest.subcells`): each that its part
/// names (`Part.subcells`), once, and no other, as `stick_declarations`
/// wrote them, a level below its own.
fn callees_of(part: &Part, callees: &[(String, String)]) -> Result<Vec<message::Subcell>, Failed> {
    let mut found = Vec::with_capacity(callees.len());
    for (path, cells) in callees {
        let callee: Part = decoded(path)?;
        let library: Library = decoded(cells)?;
        found.push(message::Subcell {
            part: MessageField::some(callee),
            cells: MessageField::some(library),
            ..Default::default()
        });
    }
    let name = |s: &message::Subcell| {
        s.part
            .as_option()
            .map(|p| p.name.clone())
            .unwrap_or_default()
    };
    found.sort_by_key(name);
    let given: Vec<String> = found.iter().map(name).collect();
    if given != part.subcells {
        return Err(Failed::Unreadable(format!(
            "the subcell {} calls {:?}, whose parts and cells are given a --callee each, but \
             those given are of {given:?}",
            part.name, part.subcells
        )));
    }
    Ok(found)
}

#[cfg(test)]
#[path = "place_rows_tests.rs"]
mod tests;
