//! The rows of a stick diagram placed as the drawing step places them
//! (ledare/layout/stick/diagram.py, `place`), with no Python: what the rows
//! step (place_rows.rs) places and the drawing program places again, each
//! refusal in the drawing step's words, from the parameters, the circuit,
//! the PDK's descriptor, the declarations and the statements that the
//! front end wrote, and the cells that the rows of cells place.

use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::{Module, Package};
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::failure::Kind;
use placement_rust_proto::ledare::rows::{
    self as message, Declarations, PlaceRequest, place_result,
};
use python_format::{is_space, repr};
use stated_parameters::{parameters_no_matched_enclosures, parameters_single_cuts, stated_pins};
use statements::Stated;
use statements_rust_proto::ledare::Statements;

/// Why the step writes no rows.
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// The rows can't be placed of what the inputs say: the words that
    /// follow the step's opening (place_rows.rs's `refusal`).
    Refused(String),
    /// An input that doesn't read, an output that can't be written, or a
    /// fault of Ledare's: none of the diagram's or the parameters'.
    Unreadable(String),
}

/// What the rows are placed of: the block's label, which refusals name,
/// its parameters, its schematic's circuit, the PDK's descriptor, the
/// rows' declarations and statements that the front end wrote, and the
/// cells that its children's own layouts drew; and the part of the subcell
/// whose rows these are, if they are a subcell's, or the subcells that the
/// block's rows of cells place.
pub struct Inputs<'a> {
    pub block: &'a str,
    pub parameters: &'a DynamicMessage,
    pub package: &'a Package,
    pub rules: &'a Pdk,
    pub declarations: &'a Declarations,
    pub statements: &'a Statements,
    pub cells: &'a [Library],
    pub part: Option<&'a Part>,
    pub subcells: &'a [message::Subcell],
}

/// The rows that `inputs` declare, placed as the drawing step places them
/// again (diagram.py's `place`) in a `Layout` of the circuit: the
/// parameters' pins read, refused in two fields; their single cuts
/// refused; their matched devices' least enclosures stated, then the
/// diagram's statements, each stating checked as `Layout.state` checks it
/// on a layout of nothing drawn yet (`stating`); the rows placed by the
/// request that those derive, with the children's cells and the modules
/// that the circuit's instances name, and their pairs checked against the
/// schematic's symmetry, among the subcells that their rows of cells
/// place. A subcell's rows aren't refused of the block's stated pins. Each
/// refusal in the words that the Python raised. With the request that it
/// placed, which place_rows' `--request` writes.
pub fn placement(inputs: &Inputs<'_>) -> Result<(PlaceRequest, Rows), Failed> {
    let block = inputs.block;
    // The subcell whose rows these are, which a refusal names.
    let subcell = inputs.part.map(|part| part.name.as_str());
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
        cut: inputs.part.is_some(),
    };
    // The pins that the block's parameters state are the block's: a
    // subcell's are its part's ports, which its own rows pin.
    if inputs.part.is_none() {
        stated_pins(parameters, block).map_err(Failed::Refused)?;
    }
    if !parameters_single_cuts(parameters)
        .map_err(Failed::Refused)?
        .is_empty()
    {
        return Err(Failed::Refused(format!(
            "{block}: its parameters state single cuts (`single_cuts`), but it draws from its \
             stick diagram, which states them itself, their reasons given in its exceptions file \
             (`guideline_decline` for `redundant_cuts`): remove them from its parameters"
        )));
    }
    // Refused in the check's own words, as `diagram.place` states them
    // before its `try`.
    let declined = parameters_no_matched_enclosures(parameters).map_err(Failed::Refused)?;
    let stated = stating(&layout, Vec::new(), declined)?;
    // The rest fails as the Python's `place` raised a ValueError there: as
    // the rows that the diagram declares can't be placed.
    let refused = |failed: Failed| match failed {
        Failed::Refused(words) => Failed::Refused(unplaced(block, subcell, &words)),
        fault => fault,
    };
    let mut diagram = Vec::new();
    for statement in &inputs.statements.statements {
        diagram.push(
            statements::from_message(statement)
                .map_err(|words| Failed::Refused(unplaced(block, subcell, &words)))?,
        );
    }
    let stated = stating(&layout, stated, diagram).map_err(refused)?;
    // The declarations as `Layout.place_declarations` made them of the
    // message, and refused it (rows/from_message.rs).
    let declarations = &rows::from_message::declared(inputs.declarations)
        .map_err(|failure| misread(block, subcell, name, failure))?;
    let mut request = rows_inputs::request(inputs.rules, declarations, module, &stated);
    request.cells = inputs.cells.to_vec();
    request.modules = rows_inputs::modules(package, module);
    request.subcells = inputs.subcells.to_vec();
    let found = match rows::messages::place(&request).result {
        Some(place_result::Result::Placed(found)) => found,
        Some(place_result::Result::Problems(problems)) => {
            return Err(failed(block, subcell, name, &problems, declarations));
        }
        None => {
            return Err(Failed::Unreadable(
                "the rows' placement gave no result".to_string(),
            ));
        }
    };
    checked_pairs(
        block,
        subcell,
        package,
        module,
        declarations,
        inputs.subcells,
    )?;
    Ok((request, found.rows.as_option().cloned().unwrap_or_default()))
}

/// The statements of `layout`, `before` and then `call`, as `Layout.state`
/// states `call` on it (`statements::stating`): refused in the words of
/// its check (`statements::state_problem`), which name the block's module.
/// A failure of the check that Python raised as no refusal of the
/// statements is a fault of Ledare's.
fn stating(
    layout: &statements::Layout<'_>,
    before: Vec<Stated>,
    call: Vec<Stated>,
) -> Result<Vec<Stated>, Failed> {
    match statements::stating(layout, before, call) {
        Ok(Ok(stated)) => Ok(stated),
        Ok(Err(words)) => Err(Failed::Refused(words)),
        Err(statements::Raised::Value(failure)) => Err(Failed::Refused(failure.to_string())),
        Err(raised) => Err(Failed::Unreadable(format!(
            "{}: the statements' check failed: {raised:?}",
            layout.package.top
        ))),
    }
}

/// `words` as the drawing step says that the rows that `block`'s diagram
/// declares can't be placed (diagram.py's `DiagramError` at the stage
/// `placement`), of its subcell `subcell`, by its def's name, where they
/// are a subcell's.
pub fn unplaced(block: &str, subcell: Option<&str>, words: &str) -> String {
    let of = subcell.map_or_else(String::new, |subcell| format!("'s subcell {subcell}"));
    format!(
        "{block}: the rows that its stick diagram{of} declares can't be placed:\n{}",
        words.trim_end_matches(is_space)
    )
}

/// The refusal of declarations that Python couldn't make of their message,
/// as `Layout.place_declarations` raised it: a `RowsError`, a constructor's
/// `DeclarationError` among them, after the module's name `name`.
fn misread(
    block: &str,
    subcell: Option<&str>,
    name: &str,
    failure: rows::native::Failure,
) -> Failed {
    match failure {
        rows::native::Failure::Error(rows::Error::Rows(words))
        | rows::native::Failure::Declaration(words) => {
            Failed::Refused(unplaced(block, subcell, &format!("{name}: {words}")))
        }
        fault => Failed::Unreadable(format!(
            "{block}: the rows' declarations failed to read: {fault:?}"
        )),
    }
}

/// The refusal of a placement that failed with `problems`, of
/// `declarations`, in a module `name`: the rows' problems as
/// `DeclarationError` renders them, or its failure, each in the words that
/// `Layout.place_rows` and `place_frames` raised, after the module's name
/// where they raised a `RowsError`. A failure of another kind, which
/// Python's placement raised as no `ValueError`, is a fault of Ledare's.
fn failed(
    block: &str,
    subcell: Option<&str>,
    name: &str,
    problems: &message::Problems,
    declarations: &Declarations,
) -> Failed {
    if !problems.problems.is_empty() {
        let rendered = rows::messages::rendered(problems, declarations);
        return Failed::Refused(unplaced(block, subcell, &format!("{name}: {rendered}")));
    }
    let failure = problems.failure.as_option().cloned().unwrap_or_default();
    let words = failure.words;
    match failure.kind.as_known() {
        Some(Kind::ROWS | Kind::DECLARATION) => {
            Failed::Refused(unplaced(block, subcell, &format!("{name}: {words}")))
        }
        Some(Kind::VALUE) => Failed::Refused(unplaced(block, subcell, &words)),
        kind => Failed::Unreadable(format!(
            "{block}: the rows' placement failed ({}): {words}",
            kind.map_or_else(|| format!("{:?}", failure.kind), |kind| format!("{kind:?}"))
        )),
    }
}

/// Checks the rows' pairs against the schematic's symmetry, among the
/// subcells that their rows of cells place
/// (`rows_inputs::check_pairs_among`), refused as `Layout.place_rows` raised: a
/// `RowsError` after the module's name, the circuit's `SymmetryError` and
/// a circuit that the check doesn't take in their own words; a part that
/// the package lacks, a `KeyError`, a fault of Ledare's.
fn checked_pairs(
    block: &str,
    subcell: Option<&str>,
    package: &Package,
    module: &Module,
    declarations: &Declarations,
    subcells: &[message::Subcell],
) -> Result<(), Failed> {
    use circuit::symmetry::Failure as Symmetry;
    use rows_inputs::Failure;
    match rows_inputs::check_pairs_among(package, module, declarations, subcells) {
        Ok(()) => Ok(()),
        Err(Failure::Rows(words)) => Err(Failed::Refused(unplaced(
            block,
            subcell,
            &format!("{}: {words}", package.top),
        ))),
        Err(Failure::Circuit(Symmetry::Symmetry(words))) => {
            Err(Failed::Refused(unplaced(block, subcell, &words)))
        }
        Err(Failure::Circuit(Symmetry::Unsupported(unsupported))) => {
            Err(Failed::Refused(unplaced(block, subcell, &unsupported.0)))
        }
        Err(Failure::Circuit(Symmetry::Missing(missing))) => Err(Failed::Unreadable(format!(
            "{block}: the circuit lacks {}",
            missing.0
        ))),
    }
}

#[cfg(test)]
#[path = "placing_tests.rs"]
mod tests;
