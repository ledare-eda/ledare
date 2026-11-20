//! Places the rows of a stick diagram in one variant of its block, Stick's
//! rows step (proposals/procedural_layouts.md, "2c: Stick's rows step";
//! decisions/authored_routing.md, "A block's stick diagram is drawn by a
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
//!     --output=<rows.binpb>
//! ```
//!
//! The diagram is named, never read: its name is in what a refusal says.
//! The parameters' message is the one that the head of their text names
//! (`# proto-message:`), as the build writes it. Where the rows can't be
//! placed, it prints why, saying which block's layout on which process
//! fails, and exits 1, writing nothing; it exits 2 where its inputs don't
//! read.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value};
use buffa_descriptor::{DescriptorPool, FieldKind, SingularKind};
use circuit_rust_proto::ledare::{Module, Package};
use parameters_rust_proto::ledare as parameters;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::failure::Kind;
use placement_rust_proto::ledare::rows::{self as message, Declarations, place_result};
use python_format::{float_repr, is_space, repr, splitlines};
use statements::Stated;
use statements_rust_proto::ledare::Statements;

/// The flags that the step reads, each required.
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

fn main() -> ExitCode {
    let flags = match flags(std::env::args().skip(1)) {
        Ok(flags) => flags,
        Err(error) => {
            eprintln!("place_rows: {error}");
            return ExitCode::from(2);
        }
    };
    match run(&flags) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failed::Refused(words)) => {
            eprintln!("{}", refusal(&flags, &words));
            ExitCode::FAILURE
        }
        Err(Failed::Unreadable(error)) => {
            eprintln!("place_rows: {error}");
            ExitCode::from(2)
        }
    }
}

/// Why the step writes no rows.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failed {
    /// The rows can't be placed of what the inputs say: the words that
    /// follow the step's opening ([`refusal`]).
    Refused(String),
    /// An input that doesn't read, an output that can't be written, or a
    /// fault of Ledare's: none of the diagram's or the parameters'.
    Unreadable(String),
}

/// Each flag's value, `--flag=value`, by its flag: every one of [`FLAGS`],
/// once, and no other.
pub(crate) fn flags(
    args: impl IntoIterator<Item = String>,
) -> Result<BTreeMap<String, String>, String> {
    let mut found = BTreeMap::new();
    for arg in args {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if !FLAGS.contains(&flag) {
            return Err(format!("{flag} is no flag of place_rows"));
        }
        if found.insert(flag.to_string(), value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some(missing) = FLAGS.iter().find(|f| !found.contains_key(**f)) {
        return Err(format!("{missing} is required"));
    }
    Ok(found)
}

/// What the step prints where it refuses, as the Python step printed it:
/// which block's layout on which process can't be drawn from which
/// diagram, at which step, and why.
pub(crate) fn refusal(flags: &BTreeMap<String, String>, words: &str) -> String {
    let flag = |name: &str| flags.get(name).map(String::as_str).unwrap_or_default();
    let diagram = flag("--diagram");
    let name = diagram.rsplit('/').next().unwrap_or(diagram);
    format!(
        "The layout of {} on {} can't be drawn from its stick diagram, {name} (step rows): \
         nothing that reads the layout can be built until it can.\n{words}",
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

/// Reads the inputs that `flags` name, places the rows and writes them.
fn run(flags: &BTreeMap<String, String>) -> Result<(), Failed> {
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
    let rows = placed(&Inputs {
        block: flag("--block"),
        parameters: &found,
        package: &decoded(flag("--circuit"))?,
        rules: &decoded(flag("--pdk-descriptor"))?,
        declarations: &decoded(flag("--declarations"))?,
        statements: &decoded(flag("--statements"))?,
    })?;
    let output = flag("--output");
    std::fs::write(output, rows.encode_to_vec())
        .map_err(|e| Failed::Unreadable(format!("{output}: {e}")))
}

/// The full name of the message of a block's built parameters, `text`, the
/// file `source`, from its head's `# proto-message:` line, which the build
/// writes at the head of every block's parameters; refused where it has
/// none (diagram.py's `message_of`).
pub(crate) fn message_of(text: &str, source: &str) -> Result<String, String> {
    for line in splitlines(text) {
        if !line.starts_with('#') {
            break;
        }
        if let Some((_, name)) = line.split_once("# proto-message:") {
            return Ok(name.trim_matches(is_space).to_string());
        }
    }
    Err(format!("{source} has no `# proto-message:` header"))
}

/// What the rows are placed of: the block's label, which refusals name,
/// its parameters, its schematic's circuit, the PDK's descriptor, and the
/// rows' declarations and statements that the front end wrote.
pub(crate) struct Inputs<'a> {
    pub block: &'a str,
    pub parameters: &'a DynamicMessage,
    pub package: &'a Package,
    pub rules: &'a Pdk,
    pub declarations: &'a Declarations,
    pub statements: &'a Statements,
}

/// The rows that `inputs` declare, placed as the drawing step places them
/// again (diagram.py's `place`) in a `Layout` of the circuit: the
/// parameters' pins read, refused in two fields; their single cuts
/// refused; their matched devices' least enclosures stated, then the
/// diagram's statements, each stating checked as `Layout.state` checks it
/// on a layout of nothing drawn yet (`stating`); the rows placed by the
/// request that those derive, and their pairs checked against the
/// schematic's symmetry. Each refusal in the words that the Python raised.
pub(crate) fn placed(inputs: &Inputs<'_>) -> Result<Rows, Failed> {
    let block = inputs.block;
    let parameters = inputs.parameters;
    let package = inputs.package;
    let name = package.top.as_str();
    let Some(module) = package.modules.iter().find(|m| m.name == name) else {
        return Err(Failed::Unreadable(format!(
            "the circuit has no module {}, its top",
            repr(name)
        )));
    };
    let tech = tech::Tech::new(inputs.rules.clone())
        .map_err(|e| Failed::Unreadable(format!("the PDK's rules: {e:?}")))?;
    // The layout as `diagram.place` states on it: no rows, nothing drawn,
    // no lowering.
    let layout = statements::Layout {
        package,
        module,
        tech: &tech,
        frozen: false,
        rows: None,
        bare: true,
        lowerings: 0,
    };
    stated_pins(parameters, block).map_err(Failed::Refused)?;
    if !parameters_single_cuts(parameters)
        .map_err(Failed::Refused)?
        .is_empty()
    {
        return Err(Failed::Refused(format!(
            "{block}: its parameters state single cuts (`single_cuts`), but it draws from its \
             stick diagram, which states them itself, their reasons given in its BUILD \
             (`guideline_declines`' `redundant_cuts`): remove them from its parameters"
        )));
    }
    // Refused in the check's own words, as `diagram.place` states them
    // before its `try`.
    let declined = parameters_no_matched_enclosures(parameters).map_err(Failed::Refused)?;
    let stated = stating(&layout, Vec::new(), declined)?;
    // The rest fails as the Python's `place` raised a ValueError there: as
    // the rows that the diagram declares can't be placed.
    let refused = |failed: Failed| match failed {
        Failed::Refused(words) => Failed::Refused(unplaced(block, &words)),
        fault => fault,
    };
    let mut diagram = Vec::new();
    for statement in &inputs.statements.statements {
        diagram.push(
            statements::from_message(statement)
                .map_err(|words| Failed::Refused(unplaced(block, &words)))?,
        );
    }
    let stated = stating(&layout, stated, diagram).map_err(refused)?;
    let request = rows_inputs::request(inputs.rules, inputs.declarations, module, &stated);
    let found = match rows::messages::place(&request).result {
        Some(place_result::Result::Placed(found)) => found,
        Some(place_result::Result::Problems(problems)) => {
            return Err(failed(block, name, &problems, inputs.declarations));
        }
        None => {
            return Err(Failed::Unreadable(
                "the rows' placement gave no result".to_string(),
            ));
        }
    };
    checked_pairs(block, package, module, inputs.declarations)?;
    Ok(found.rows.as_option().cloned().unwrap_or_default())
}

/// The statements of `layout`, `before` and then `call`, as `Layout.state`
/// states `call` on it: none where `call` is empty; else refused in the
/// words of its check (`statements::state_problem`), which name the block's
/// module, and each of `call` that isn't stated already added after
/// `before`. A failure of the check that Python raised as no refusal of the
/// statements is a fault of Ledare's.
fn stating(
    layout: &statements::Layout<'_>,
    before: Vec<Stated>,
    call: Vec<Stated>,
) -> Result<Vec<Stated>, Failed> {
    if call.is_empty() {
        return Ok(before);
    }
    let count = before.len();
    let all: Vec<Stated> = before.iter().chain(&call).cloned().collect();
    match statements::state_problem(layout, &statements::Typed(&all), count) {
        Ok(None) => {}
        Ok(Some(words)) => return Err(Failed::Refused(words)),
        Err(statements::Raised::Value(failure)) => {
            return Err(Failed::Refused(failure.to_string()));
        }
        Err(raised) => {
            return Err(Failed::Unreadable(format!(
                "{}: the statements' check failed: {raised:?}",
                layout.package.top
            )));
        }
    }
    let mut stated = before;
    for statement in call {
        if !stated.contains(&statement) {
            stated.push(statement);
        }
    }
    Ok(stated)
}

/// `words` as the drawing step says that the rows that `block`'s diagram
/// declares can't be placed (diagram.py's `DiagramError` at the stage
/// `placement`).
pub(crate) fn unplaced(block: &str, words: &str) -> String {
    format!(
        "{block}: the rows that its stick diagram declares can't be placed:\n{}",
        words.trim_end_matches(is_space)
    )
}

/// The refusal of a placement that failed with `problems`, of
/// `declarations`, in a module `name`: the rows' problems as
/// `DeclarationError` renders them, or its failure, each in the words that
/// `Layout.place_rows` and `place_frames` raised, after the module's name
/// where they raised a `RowsError`. A failure of another kind, which
/// Python's placement raised as no `ValueError`, is a fault of Ledare's.
fn failed(
    block: &str,
    name: &str,
    problems: &message::Problems,
    declarations: &Declarations,
) -> Failed {
    if !problems.problems.is_empty() {
        let rendered = rows::messages::rendered(problems, declarations);
        return Failed::Refused(unplaced(block, &format!("{name}: {rendered}")));
    }
    let failure = problems.failure.as_option().cloned().unwrap_or_default();
    let words = failure.words;
    match failure.kind.as_known() {
        Some(Kind::ROWS | Kind::DECLARATION) => {
            Failed::Refused(unplaced(block, &format!("{name}: {words}")))
        }
        Some(Kind::VALUE) => Failed::Refused(unplaced(block, &words)),
        kind => Failed::Unreadable(format!(
            "{block}: the rows' placement failed ({}): {words}",
            kind.map_or_else(|| format!("{:?}", failure.kind), |kind| format!("{kind:?}"))
        )),
    }
}

/// Checks the rows' pairs against the schematic's symmetry
/// (`rows_inputs::check_pairs`), refused as `Layout.place_rows` raised: a
/// `RowsError` after the module's name, the circuit's `SymmetryError` and
/// a circuit that the check doesn't take in their own words; a part that
/// the package lacks, a `KeyError`, a fault of Ledare's.
fn checked_pairs(
    block: &str,
    package: &Package,
    module: &Module,
    declarations: &Declarations,
) -> Result<(), Failed> {
    use circuit::symmetry::Failure as Symmetry;
    use rows_inputs::Failure;
    match rows_inputs::check_pairs(package, module, declarations) {
        Ok(()) => Ok(()),
        Err(Failure::Rows(words)) => Err(Failed::Refused(unplaced(
            block,
            &format!("{}: {words}", package.top),
        ))),
        Err(Failure::Circuit(Symmetry::Symmetry(words))) => {
            Err(Failed::Refused(unplaced(block, &words)))
        }
        Err(Failure::Circuit(Symmetry::Unsupported(unsupported))) => {
            Err(Failed::Refused(unplaced(block, &unsupported.0)))
        }
        Err(Failure::Circuit(Symmetry::Missing(missing))) => Err(Failed::Unreadable(format!(
            "{block}: the circuit lacks {}",
            missing.0
        ))),
    }
}

/// The names of the top-level repeated fields of `message`'s type whose
/// messages are `wanted`, by its full name, in the order of their
/// declaration, by which a block's parameters state what Ledare finds by
/// its type, never by a field's name: refused, in `refusal`'s words of
/// their number and their names, where there are two or more
/// (layout.py's `_stated_field`).
fn stated_field(
    message: &DynamicMessage,
    wanted: &str,
    refusal: impl Fn(usize, &str) -> String,
) -> Result<Option<(String, u32)>, String> {
    let pool = message.pool();
    let full_name = message.message_descriptor().full_name();
    let found: Vec<(String, u32)> = file_format::fields(pool, full_name)
        .unwrap_or_default()
        .into_iter()
        .filter(|field| match field.kind {
            FieldKind::List(SingularKind::Message(index)) => {
                pool.message(index).full_name() == wanted
            }
            _ => false,
        })
        .map(|field| (field.name, field.number))
        .collect();
    if found.len() > 1 {
        let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
        return Err(refusal(found.len(), &names.join(", ")));
    }
    Ok(found.into_iter().next())
}

/// The messages of `message`'s field `number`, a repeated message field,
/// each as `M`.
fn items<M: Message + Default>(message: &DynamicMessage, number: u32) -> Result<Vec<M>, String> {
    let Some(Value::List(items)) = message.field_by_number(number) else {
        return Ok(Vec::new());
    };
    items
        .iter()
        .filter_map(|item| match item {
            Value::Message(item) => Some(item.to_message::<M>().map_err(|e| e.to_string())),
            _ => None,
        })
        .collect()
}

/// Checks the pins' places that `parameters` state, in their one top-level
/// repeated `ledare.EdgePin` field: refused, naming `block`, where they
/// have two such fields, and where a pin's place is no whole number of nm
/// (diagram.py's `stated_pins`, which `place` reads before it places).
pub(crate) fn stated_pins(parameters: &DynamicMessage, block: &str) -> Result<(), String> {
    let field = stated_field(parameters, "ledare.EdgePin", |count, fields| {
        format!(
            "{block}: the parameters have {count} fields of stated pins ({fields}): a block \
             states where its pins stand in one top-level repeated ledare.EdgePin field"
        )
    })?;
    let Some((_, number)) = field else {
        return Ok(());
    };
    let Some(Value::List(pins)) = parameters.field_by_number(number) else {
        return Ok(());
    };
    for pin in pins {
        let Value::Message(pin) = pin else {
            continue;
        };
        let at = pin
            .message_descriptor()
            .field_by_name("at")
            .and_then(|field| pin.field_by_number(field.number()));
        if let Some(Value::Message(at)) = at {
            length_nm(at)?;
        }
    }
    Ok(())
}

/// Whether `length`, a `ledare.Length`, is a whole number of nm, refused as
/// Python's `units.length_nm` refuses it, which a pin's place is read by: a
/// number of nm beyond a 64-bit integer, which Python's ints hold, is one,
/// but not µm whose nm overflow a double, of which Python's `round` raised
/// an `OverflowError`.
fn length_nm(length: &DynamicMessage) -> Result<(), String> {
    use file_format::LengthError;
    match file_format::length_nm(length) {
        Err(LengthError::Beyond64Bits(um)) if (um * 1000.0).is_infinite() => Err(format!(
            "{} um is no length in nanometers: times 1000 it is beyond any double",
            float_repr(um)
        )),
        Ok(_) | Err(LengthError::Beyond64Bits(_)) => Ok(()),
        Err(LengthError::NoValue) => Err("length is unset".to_string()),
        Err(LengthError::NotWhole(um)) => Err(format!(
            "{} um is not a whole number of nanometers",
            float_repr(um)
        )),
        Err(LengthError::NotFinite(um)) if um.is_nan() => {
            Err("cannot convert float NaN to integer".to_string())
        }
        Err(LengthError::NotFinite(_)) => {
            Err("cannot convert float infinity to integer".to_string())
        }
    }
}

/// `values` as statements.py's `_side` writes a side of a statement: sorted,
/// each once.
fn side(values: &[String]) -> Vec<String> {
    values
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// `statement`, refused in the words of its own check (`stated_problem`),
/// as layout.py's `_written` refuses a statement as written.
fn written(statement: Stated) -> Result<Stated, String> {
    match statements::stated_problem(&statement) {
        Some(wrong) => Err(wrong),
        None => Ok(statement),
    }
}

/// The statements of nets that keep single cuts that `parameters` hold in
/// their one top-level repeated `ledare.SingleCuts` field: refused where
/// they have two such fields, or a statement that its own check refuses
/// (layout.py's `parameters_single_cuts`).
pub(crate) fn parameters_single_cuts(parameters: &DynamicMessage) -> Result<Vec<Stated>, String> {
    let field = stated_field(parameters, "ledare.SingleCuts", |count, fields| {
        format!(
            "the parameters have {count} fields of single cuts ({fields}): a block states \
             them in one top-level repeated ledare.SingleCuts field"
        )
    })?;
    let Some((_, number)) = field else {
        return Ok(Vec::new());
    };
    items::<parameters::SingleCuts>(parameters, number)?
        .into_iter()
        .map(|stated| {
            let mut at = stated.at.clone();
            at.sort();
            written(Stated::SingleCuts(statements::SingleCuts {
                nets: side(&stated.nets),
                why: stated.why.clone().unwrap_or_default(),
                at,
            }))
        })
        .collect()
}

/// The statements of matched devices whose cuts keep their layers' own
/// least enclosures that `parameters` hold in their one top-level repeated
/// `ledare.NoMatchedEnclosures` field: refused where they have two such
/// fields, or a statement that its own check refuses (layout.py's
/// `parameters_no_matched_enclosures`).
pub(crate) fn parameters_no_matched_enclosures(
    parameters: &DynamicMessage,
) -> Result<Vec<Stated>, String> {
    let field = stated_field(parameters, "ledare.NoMatchedEnclosures", |count, fields| {
        format!(
            "the parameters have {count} fields of matched devices' least enclosures \
             ({fields}): a block states them in one top-level repeated \
             ledare.NoMatchedEnclosures field"
        )
    })?;
    let Some((_, number)) = field else {
        return Ok(Vec::new());
    };
    items::<parameters::NoMatchedEnclosures>(parameters, number)?
        .into_iter()
        .map(|stated| {
            written(Stated::NoMatchedEnclosures(
                statements::NoMatchedEnclosures {
                    devices: side(&stated.devices),
                    why: stated.why.clone().unwrap_or_default(),
                },
            ))
        })
        .collect()
}

#[cfg(test)]
#[path = "place_rows_tests.rs"]
mod tests;
