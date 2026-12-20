// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows that a block's drawing declares placed as the drawing step
//! places them, with no Python: a stick diagram's (as the Python drawing's
//! `place` did), which the rows step (place_rows.rs) places and the
//! drawing program places again, and a procedural layout's, which the
//! drawing program places again as the drawing step's script mode did
//! (ledare/layout/procedural/script_layout.py, `placed`); each refusal in
//! the drawing step's words, from the parameters, the circuit, the PDK's
//! rules, the declarations and the statements that the front end or the
//! host wrote, and the cells that the rows of cells place.

use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::{Module, Package};
use ledare_literals::quoted;
use part_rust_proto::ledare::stick::Part;
use placement_rust_proto::ledare::rows::failure::Kind;
use placement_rust_proto::ledare::rows::{
    self as message, Declarations, PlaceRequest, Placed, Untaken, place_result,
};
use python_format::is_space;
use stated_parameters::{
    PinsRefused, parameters_no_matched_enclosures, parameters_single_cuts, stated_pins,
};
use statements::Stated;
use statements_rust_proto::ledare::Statements;
use tech::Tech;

/// Why the step writes no rows.
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// The rows can't be placed of what the inputs say, as the Python raised
    /// a LayoutError before it placed them, its parameters' among them: the
    /// words that follow the step's opening (place_rows.rs's `refusal`).
    Refused(String),
    /// A refusal of another of the ValueError's classes, as the Python
    /// raised it before it placed the rows: its class, "ValueError" (a pin's
    /// place of no whole nm) or "TechError", and its words.
    RefusedAs(&'static str, String),
    /// The rows themselves can't be placed, as the Python's `place` raised a
    /// ValueError there, and said it as the rows that its diagram or script
    /// declares can't be placed (`unplaced`).
    Unplaced(Unplaced),
    /// An input that doesn't read, an output that can't be written, or a
    /// fault of Ledare's: none of the diagram's or the parameters'.
    Unreadable(String),
    /// An error of another of Python's classes, which the drawing step
    /// raised as no refusal, ending in a traceback: the class's name and
    /// its words.
    Raised(&'static str, String),
}

impl Failed {
    /// What the step says of a refusal after its opening, in its words:
    /// the rows' own after their opening (`Unplaced::said`); None of a
    /// failure that is no refusal.
    pub fn refusal(&self) -> Option<String> {
        match self {
            Failed::Refused(words) | Failed::RefusedAs(_, words) => Some(words.clone()),
            Failed::Unplaced(found) => Some(found.said()),
            Failed::Unreadable(_) | Failed::Raised(..) => None,
        }
    }
}

/// The rows that a block's diagram or script declares can't be placed:
/// what declares them, the block, the subcell whose rows they are, by its
/// def's or its function's name, none for the block's, and the rows' own
/// words, as the error that the Python's `place` caught said them.
#[derive(Debug, PartialEq, Eq)]
pub struct Unplaced {
    pub form: Form,
    pub block: String,
    pub subcell: Option<String>,
    pub words: String,
}

impl Unplaced {
    /// The words that the step says of it (`unplaced`).
    pub fn said(&self) -> String {
        unplaced(self.form, &self.block, self.subcell.as_deref(), &self.words)
    }
}

/// The failure of the rows that `form` declares of the block `block`, its
/// subcell `subcell`'s where they are a subcell's, that can't be placed
/// for `words` (`Failed::Unplaced`).
fn unplaced_by(form: Form, block: &str, subcell: Option<&str>, words: &str) -> Failed {
    Failed::Unplaced(Unplaced {
        form,
        block: block.to_string(),
        subcell: subcell.map(str::to_string),
        words: words.to_string(),
    })
}

/// What the rows are declared by: a stick diagram, whose drawing step
/// refuses the parameters' single cuts and states their matched devices'
/// least enclosures itself; or a procedural layout, whose host stated both
/// among the statements that it wrote, which its drawing states in one
/// call (script_layout.py's `placed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Diagram,
    Script,
}

impl Form {
    /// What declares the rows, in a refusal's words.
    pub fn noun(self) -> &'static str {
        match self {
            Form::Diagram => "stick diagram",
            Form::Script => "procedural layout",
        }
    }
}

/// What the rows are placed of: the block's label, which refusals name,
/// its parameters, its schematic's circuit, the PDK's rules, as the layout
/// made them of its descriptor, the rows' declarations and statements that
/// the front end or the host wrote; the part of the subcell whose rows
/// these are, if they are a subcell's; and what declares them (`form`).
pub struct Inputs<'a> {
    pub block: &'a str,
    pub parameters: &'a DynamicMessage,
    pub package: &'a Package,
    pub tech: &'a Tech,
    pub declarations: &'a Declarations,
    pub statements: &'a Statements,
    pub part: Option<&'a Part>,
    pub form: Form,
}

/// What the placement's request carries of the rows of cells beside the
/// declarations: the cells that the children's own layouts drew, whether
/// it carries the modules below the circuit's top, and the subcells that
/// the block's rows of cells place, which the rows' pairs are checked
/// among. The rows step's are what it is given, every one; the drawing
/// step's are those of the instances that its rows of cells place, and
/// none where it declares no row of cells (`Layout._row_children`).
#[derive(Clone, Debug, Default)]
pub struct Carried {
    pub cells: Vec<Library>,
    pub modules: bool,
    pub subcells: Vec<message::Subcell>,
    pub child_interfaces: Vec<message::ChildInterface>,
}

/// What the rows' placement read before it placed them: the statements
/// stated, in their order, each once, as `Layout.state` left them, and the
/// declarations as Python made them of their message
/// (rows/from_message.rs).
#[derive(Debug)]
pub struct Read {
    pub stated: Vec<Stated>,
    pub declarations: Declarations,
}

/// The rows placed: the request that placed them, which carries the
/// declarations as read and which place_rows' `--request` writes; the
/// placement's result, the rows and what only the drawing reads of them;
/// and the statements stated before the rows were placed.
#[derive(Debug)]
pub struct Placement {
    pub request: PlaceRequest,
    pub placed: Placed,
    pub stated: Vec<Stated>,
}

/// The rows that `inputs` declare placed as the drawing step places them
/// again in a `Layout` of the circuit (`read`, then `place`), with what
/// the request carries of their rows of cells, `carried`.
pub fn placement(inputs: &Inputs<'_>, carried: Carried) -> Result<Placement, Failed> {
    place(inputs, read(inputs)?, carried)
}

/// The block's module of `inputs`, its circuit's top, and the subcell
/// whose rows these are, which a refusal names, none of an empty name, as
/// Python's `if subcell` reads it.
fn top<'a>(inputs: &Inputs<'a>) -> Result<(&'a Module, Option<&'a str>), Failed> {
    let package = inputs.package;
    let Some(module) = package.modules.iter().find(|m| m.name == package.top) else {
        return Err(Failed::Unreadable(format!(
            "the circuit has no module {}, its top",
            quoted(&package.top)
        )));
    };
    let subcell = inputs
        .part
        .map(|part| part.name.as_str())
        .filter(|name| !name.is_empty());
    Ok((module, subcell))
}

/// What the rows' placement reads of `inputs` before it places them, as
/// the drawing step read it in a `Layout` of the circuit: the parameters'
/// pins read, refused in two fields; of a diagram, the parameters' single
/// cuts refused and their matched devices' least enclosures stated, then
/// the diagram's statements (the Python drawing's `place`), and of a script, the
/// statements that the host wrote, in one call (script_layout.py's
/// `placed`), each stating checked as `Layout.state` checks it on a layout
/// of nothing drawn yet (`stating`); and the declarations read as
/// `place_declarations` read them. A subcell's rows aren't refused of the
/// block's stated pins. Each refusal in the words that the Python raised.
pub fn read(inputs: &Inputs<'_>) -> Result<Read, Failed> {
    let block = inputs.block;
    let form = inputs.form;
    let (module, subcell) = top(inputs)?;
    let parameters = inputs.parameters;
    // The layout as the drawing step states on it: no rows, nothing drawn,
    // no lowering.
    let layout = statements::Layout {
        package: inputs.package,
        module,
        tech: inputs.tech,
        frozen: false,
        rows: None,
        bare: true,
        lowerings: 0,
        cut: inputs.part.is_some(),
    };
    // The pins that the block's parameters state are the block's: a
    // subcell's are its part's ports, which its own rows pin.
    if inputs.part.is_none() {
        stated_pins(parameters, block).map_err(|refused| match refused {
            PinsRefused::Refused(words) => Failed::Refused(words),
            PinsRefused::Value(words) => Failed::RefusedAs("ValueError", words),
            PinsRefused::Raised(class, words) => Failed::Raised(class, words),
        })?;
    }
    let stated = match form {
        Form::Diagram => {
            if !parameters_single_cuts(parameters)
                .map_err(Failed::Refused)?
                .is_empty()
            {
                return Err(Failed::Refused(format!(
                    "{block}: its parameters state single cuts (`single_cuts`), but it draws \
                     from its stick diagram, which states them itself, their reasons given in \
                     its exceptions file (`guideline_decline` for `redundant_cuts`): remove \
                     them from its parameters"
                )));
            }
            // Refused in the check's own words, as the Python drawing's `place` stated
            // them before its `try`.
            let declined = parameters_no_matched_enclosures(parameters).map_err(Failed::Refused)?;
            stating(&layout, Vec::new(), declined)?
        }
        // The host stated the parameters' single cuts and least enclosures
        // among the statements that it wrote.
        Form::Script => Vec::new(),
    };
    // The rest fails as the Python's `place` raised a ValueError there: as
    // the rows that the diagram or the script declares can't be placed.
    let refused = |failed: Failed| match failed {
        Failed::Refused(words) | Failed::RefusedAs(_, words) => {
            unplaced_by(form, block, subcell, &words)
        }
        fault => fault,
    };
    let mut written = Vec::new();
    for statement in &inputs.statements.statements {
        written.push(
            statements::from_message(statement)
                .map_err(|words| unplaced_by(form, block, subcell, &words))?,
        );
    }
    let stated = stating(&layout, stated, written).map_err(refused)?;
    // The declarations as `Layout.place_declarations` made them of the
    // message, and refused it (rows/from_message.rs).
    let declarations = rows::from_message::declared(inputs.declarations)
        .map_err(|failure| misread(form, block, subcell, &module.name, failure))?;
    Ok(Read {
        stated,
        declarations,
    })
}

/// The rows that `inputs` declare, of what the placement `read` of them,
/// placed by the request that those derive, with what it carries of the
/// rows of cells, `carried`, and their pairs checked against the
/// schematic's symmetry, among the subcells that their rows of cells place;
/// each refusal in the words that the Python raised.
pub fn place(inputs: &Inputs<'_>, read: Read, carried: Carried) -> Result<Placement, Failed> {
    place_untaken(inputs, read, carried, &[])
}

/// The rows placed as [`place`] places them, with `untaken`, by row, the
/// nets whose contacts the routing takes none of, whose pads the rows draw
/// at their least area (`PlaceRequest.untaken`), as the drawing program
/// places them again once it has read the routing's graph.
pub fn place_untaken(
    inputs: &Inputs<'_>,
    read: Read,
    carried: Carried,
    untaken: &[Untaken],
) -> Result<Placement, Failed> {
    let block = inputs.block;
    let form = inputs.form;
    let (module, subcell) = top(inputs)?;
    let package = inputs.package;
    let name = module.name.as_str();
    let Read {
        stated,
        declarations,
    } = read;
    let mut request = rows_inputs::request(inputs.tech.pdk(), &declarations, module, &stated);
    drop(declarations);
    request.cells = carried.cells;
    if carried.modules {
        request.modules = rows_inputs::modules(package, module);
    }
    request.subcells = carried.subcells;
    request.child_interfaces = carried.child_interfaces;
    // Of a capacitor drawn in part, the units that this layout's own rows
    // are to draw, as its part and its subcells' count them.
    request.units = rows_inputs::own_units(module, inputs.part, &request.subcells);
    request.untaken = untaken.to_vec();
    request.script = !untaken.is_empty() && matches!(form, Form::Script);
    let none = Declarations::default();
    let declared = request.declarations.as_option().unwrap_or(&none);
    let placed = match rows::messages::place(&request).result {
        Some(place_result::Result::Placed(found)) => found,
        Some(place_result::Result::Problems(problems)) => {
            return Err(failed(form, block, subcell, name, &problems, declared));
        }
        None => {
            return Err(Failed::Unreadable(
                "the rows' placement gave no result".to_string(),
            ));
        }
    };
    checked_pairs(
        form,
        block,
        subcell,
        package,
        module,
        declared,
        &request.subcells,
    )?;
    Ok(Placement {
        request,
        placed: *placed,
        stated,
    })
}

/// The statements of `layout`, `before` and then `call`, as `Layout.state`
/// states `call` on it (`statements::stating`): refused in the words of
/// its check (`statements::state_problem`), which name the block's module;
/// and what the check raises as `Layout.state` raised it
/// (`Raising::said`): a ValueError the step's refusal, another class a
/// traceback.
fn stating(
    layout: &statements::Layout<'_>,
    before: Vec<Stated>,
    call: Vec<Stated>,
) -> Result<Vec<Stated>, Failed> {
    match statements::stating(layout, before, call) {
        Ok(Ok(stated)) => Ok(stated),
        Ok(Err(words)) => Err(Failed::Refused(words)),
        // As `Layout.state` raised it and the step says it, a refusal of
        // its own class: a ValueError, or the rules' TechError.
        Err(raised) => {
            let raising = raised.raising();
            let class = match &raising {
                statements::Raising::Rules(error) => error.class().name(),
                _ => "ValueError",
            };
            Err(match raising.said() {
                statements::Said::Refused(words) => Failed::RefusedAs(class, words),
                statements::Said::Traceback(class, words) => Failed::Raised(class, words),
            })
        }
    }
}

/// `words` as the drawing step says that the rows that `block`'s diagram
/// or script, as `form` says, declares can't be placed (diagram.py's
/// `DiagramError` at the stage `placement`, script_layout.py's
/// `LayoutError`), of its subcell `subcell`, by its def's or its
/// function's name, where they are a subcell's.
pub fn unplaced(form: Form, block: &str, subcell: Option<&str>, words: &str) -> String {
    let of = subcell
        .filter(|subcell| !subcell.is_empty())
        .map_or_else(String::new, |subcell| format!("'s subcell {subcell}"));
    format!(
        "{block}: the rows that its {}{of} declares can't be placed:\n{}",
        form.noun(),
        words.trim_end_matches(is_space)
    )
}

/// The refusal of declarations that Python couldn't make of their message,
/// as `Layout.place_declarations` raised it: a `RowsError`, a constructor's
/// `DeclarationError` among them, after the module's name `name`.
fn misread(
    form: Form,
    block: &str,
    subcell: Option<&str>,
    name: &str,
    failure: rows::native::Failure,
) -> Failed {
    match failure {
        rows::native::Failure::Error(rows::Error::Rows(words))
        | rows::native::Failure::Declaration(words) => {
            unplaced_by(form, block, subcell, &format!("{name}: {words}"))
        }
        rows::native::Failure::Raised(class, words) => python_error(class, &words),
        fault => Failed::Unreadable(format!(
            "{block}: the rows' declarations failed to read: {fault:?}"
        )),
    }
}

/// The refusal of a placement that failed with `problems`, of
/// `declarations`, in a module `name`: the rows' problems as
/// `DeclarationError` renders them, or its failure, each in the words that
/// `Layout.place_rows` and `place_frames` raised, after the module's name
/// where they raised a `RowsError`; a failure of another kind, which
/// Python's placement raised as no `ValueError`, as its class and its
/// words (`raised`).
fn failed(
    form: Form,
    block: &str,
    subcell: Option<&str>,
    name: &str,
    problems: &message::Problems,
    declarations: &Declarations,
) -> Failed {
    let unplaced = |words: &str| unplaced_by(form, block, subcell, words);
    if rows::messages::has_problems(problems) {
        let rendered = rows::messages::rendered(problems, declarations);
        return unplaced(&format!("{name}: {rendered}"));
    }
    let failure = problems.failure.as_option().cloned().unwrap_or_default();
    let words = failure.words;
    match failure.kind.as_known() {
        Some(Kind::ROWS | Kind::DECLARATION) => unplaced(&format!("{name}: {words}")),
        Some(Kind::VALUE) => unplaced(&words),
        Some(kind) => python_error(raised(kind), &words),
        None => Failed::Unreadable(format!(
            "{block}: the rows' placement failed ({:?}): {words}",
            failure.kind
        )),
    }
}

/// Python's error of `class` made of `words`, as its `str()` gives them: a
/// KeyError's the words' repr, as `KeyError(words)` gives its key's, quoted
/// and escaped; any other's the words themselves.
fn python_error(class: &'static str, words: &str) -> Failed {
    let words = if class == "KeyError" {
        quoted(words)
    } else {
        words.to_string()
    };
    Failed::Raised(class, words)
}

/// The name of Python's class of the error that a placement's failure of
/// `kind` was raised as (rows/native.py's `_RAISED`).
pub fn raised(kind: Kind) -> &'static str {
    match kind {
        Kind::ROWS => "RowsError",
        Kind::VALUE => "ValueError",
        Kind::KEY => "KeyError",
        Kind::INDEX => "IndexError",
        Kind::ASSERTION => "AssertionError",
        Kind::OVERFLOW => "OverflowError",
        Kind::RUNTIME => "RuntimeError",
        Kind::ZERO_DIVISION => "ZeroDivisionError",
        Kind::STOP_ITERATION => "StopIteration",
        Kind::DECLARATION => "DeclarationError",
    }
}

/// Checks the rows' pairs against the schematic's symmetry, among the
/// subcells that their rows of cells place
/// (`rows_inputs::check_pairs_among`), refused as `Layout.place_rows` raised: a
/// `RowsError` after the module's name, the circuit's `SymmetryError` and
/// a circuit that the check doesn't take in their own words; a part that
/// the package lacks, a `KeyError`, a fault of Ledare's.
fn checked_pairs(
    form: Form,
    block: &str,
    subcell: Option<&str>,
    package: &Package,
    module: &Module,
    declarations: &Declarations,
    subcells: &[message::Subcell],
) -> Result<(), Failed> {
    use circuit::symmetry::Failure as Symmetry;
    use rows_inputs::Failure;
    let unplaced = |words: &str| unplaced_by(form, block, subcell, words);
    match rows_inputs::check_pairs_for(package, module, declarations, subcells, subcell.is_some()) {
        Ok(()) => Ok(()),
        Err(Failure::Rows(words)) => Err(unplaced(&format!("{}: {words}", package.top))),
        Err(Failure::Circuit(Symmetry::Symmetry(words))) => Err(unplaced(&words)),
        Err(Failure::Circuit(Symmetry::Unsupported(unsupported))) => Err(unplaced(&unsupported.0)),
        Err(Failure::Circuit(Symmetry::Missing(missing))) => {
            Err(python_error("KeyError", &missing.0))
        }
    }
}

#[cfg(test)]
#[path = "placing_tests.rs"]
mod tests;
