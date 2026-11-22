//! The layout's run of a script: its inputs, its state that its words read
//! and record into, which the run, every host's (`procedural_host`),
//! holds as the host's own, and its outputs
//! (proposals/done/procedural_layouts.md, "The host", "The interpreter").

use std::cell::RefCell;

use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::{Module, Package};
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::Declarations;
use procedural_host::{Diagnostic, Host, MAX_STEPS, Script};
use starlark::any::ProvidesStaticType;
use statements::Stated;
use statements_rust_proto::ledare::Statements;
use tech::Tech;

use crate::checks;
use crate::recorder::Recorder;
use crate::words;

/// What a script is evaluated with: its name and text, the variant's
/// parameters, the circuit from the block's schematic, the PDK's
/// descriptor, whose rules the rows are placed by, and the cells of the
/// blocks that its rows of cells place.
pub struct Inputs {
    script: Script,
    file: String,
    parameters: DynamicMessage,
    package: Package,
    top: usize,
    tech: Tech,
    cells: Vec<Library>,
}

impl Inputs {
    /// The inputs of the script `text`, which `script` names, the path that
    /// its places and errors give (`blocks/x/x.stk.star`), whose file's
    /// name the rows' sources give (`x.stk.star:12`); `parameters`, the
    /// variant's parameters, decoded by the descriptor set of the block's
    /// protos; `package`, the circuit from the block's schematic; and `pdk`,
    /// the PDK's descriptor. Fails where the package lacks its top module,
    /// or the descriptor has no layout rules.
    pub fn new(
        script: &str,
        text: String,
        parameters: DynamicMessage,
        package: Package,
        pdk: Pdk,
    ) -> Result<Inputs, String> {
        let Some(top) = package.modules.iter().position(|m| m.name == package.top) else {
            return Err(format!(
                "the circuit has no module {:?}, its top",
                package.top
            ));
        };
        let tech = Tech::new(pdk).map_err(|e| format!("the PDK's rules: {e}"))?;
        Ok(Inputs {
            script: Script::new(script, text, parameters.clone()),
            file: script.rsplit('/').next().unwrap_or(script).to_string(),
            parameters,
            package,
            top,
            tech,
            cells: Vec::new(),
        })
    }

    /// The inputs given `cells`, the cells of the blocks that the script's
    /// rows of cells place, each the Library that a child's own layout
    /// drew, as Stick's rows step is given them (place_rows' `--cells`):
    /// the rows' placement finds each by its `top`, the module that an
    /// instance of the circuit names (`PlaceRequest.cells`). None for a
    /// leaf.
    pub fn with_cells(self, cells: Vec<Library>) -> Inputs {
        Inputs { cells, ..self }
    }

    /// The path that the script's places and errors give.
    pub fn script(&self) -> &str {
        self.script.path()
    }

    /// The script's text.
    pub fn text(&self) -> &str {
        self.script.text()
    }

    /// The script's file's name, which the rows' sources give.
    pub(crate) fn file(&self) -> &str {
        &self.file
    }

    /// The circuit from the block's schematic.
    pub(crate) fn package(&self) -> &Package {
        &self.package
    }

    /// The circuit's top module, the block's.
    pub(crate) fn module(&self) -> &Module {
        &self.package.modules[self.top]
    }

    /// The PDK's rules.
    pub(crate) fn tech(&self) -> &Tech {
        &self.tech
    }

    /// The cells of the blocks that the rows of cells place.
    pub(crate) fn cells(&self) -> &[Library] {
        &self.cells
    }
}

/// What a run gives: what Stick's first three steps give of a diagram, so
/// that the drawing step reads a script's as it reads a diagram's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outputs {
    /// The rows' declarations, one frame of no name, with the meets between
    /// its rows of cells and the groups of their instances whose fill
    /// exclusions merge, as `place_rows` writes them.
    pub declarations: Declarations,
    /// The statements that the rows draw by, as stated before the rows were
    /// placed: the parameters' first.
    pub statements: Statements,
    /// The rows as placed.
    pub rows: Rows,
    /// The routing IR and the layout's statements, each name's provenance,
    /// the abutting edges, the pins' places, the layers left open and
    /// whether the drawing is its own image top to bottom, and of rows of
    /// cells the pins passed through, the meets and the fill's exclusions;
    /// its frames' index and `freed` empty, as a script has no
    /// tracks, and `unpaired` empty, as an image attaches each of its
    /// terminals by name.
    pub expanded: Expanded,
}

/// The layout's state during a run, the host's own, which the run's
/// [`Host`] holds: the inputs, and what the words recorded.
#[derive(ProvidesStaticType)]
pub(crate) struct Layout<'a> {
    pub inputs: &'a Inputs,
    pub recorder: RefCell<Recorder>,
}

impl<'a> Layout<'a> {
    /// The layout of the run that `host` runs.
    pub fn of<'b>(host: &'b Host<'a>) -> &'b Layout<'a> {
        host.state::<Layout<'a>>()
    }
}

/// The layout of `inputs` as the statements' check reads it, with `rows`
/// placed, None before they are, nothing drawn but them, and no lowering.
fn checked_layout<'a>(
    inputs: &'a Inputs,
    rows: Option<&'a [statements::Row]>,
) -> statements::Layout<'a> {
    statements::Layout {
        package: &inputs.package,
        module: inputs.module(),
        tech: &inputs.tech,
        frozen: false,
        rows,
        bare: rows.is_none(),
        lowerings: 0,
    }
}

/// What the statements' check raised, which no statement of a script's
/// reaches but a value's own failure, in its words, else as a fault of
/// Ledare's.
fn raised(inputs: &Inputs, raised: statements::Raised) -> String {
    match raised {
        statements::Raised::Value(failure) => failure.to_string(),
        raised => format!(
            "{}: the statements' check failed, a fault of Ledare's: {raised:?}",
            inputs.package.top
        ),
    }
}

/// The statements of the layout of `inputs` once `call` is stated on it,
/// `before` those stated already, with `rows` placed, None before they
/// are, and nothing drawn but them (`Layout.state`, `statements::stating`),
/// with the images' checks where `images` is true, else without them, for
/// the checks after the run: refused in the words of its check, which name
/// the block's module, or, where the check fails as Python raised no
/// refusal of the statements, as a fault of Ledare's.
pub(crate) fn stating(
    inputs: &Inputs,
    rows: Option<&[statements::Row]>,
    before: Vec<Stated>,
    call: Vec<Stated>,
    images: bool,
) -> Result<Vec<Stated>, String> {
    let layout = checked_layout(inputs, rows);
    let stated = if images {
        statements::stating(&layout, before, call)
    } else {
        statements::stating_but_images(&layout, before, call)
    };
    stated.unwrap_or_else(|failure| Err(raised(inputs, failure)))
}

/// The images' checks of `stated`, every statement of the layout of
/// `inputs` with `rows` placed (`statements::images_problem`): the place
/// among them of the statement that they refuse, and their words.
pub(crate) fn images_problem(
    inputs: &Inputs,
    rows: Option<&[statements::Row]>,
    stated: &[Stated],
) -> Option<(usize, String)> {
    let layout = checked_layout(inputs, rows);
    match statements::images_problem(&layout, &statements::Typed(stated)) {
        Ok(found) => found,
        Err(failure) => Some((stated.len().saturating_sub(1), raised(inputs, failure))),
    }
}

/// The parameters' statements, stated as a layout generator states them
/// before it draws (`LayoutGenerator.draw`): its single cuts and its
/// matched devices' least enclosures, found by their messages' types
/// (`stated_parameters`), each field's a call of its own, so that what
/// refuses one names its field, on the layout before the script runs.
/// Refused at no place of the script's: a message with two fields of
/// either, a statement that its own check refuses, or one that the
/// layout's check refuses.
fn parameters_statements(inputs: &Inputs) -> Result<Vec<(Stated, String)>, Diagnostic> {
    let mut stated: Vec<Stated> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    for field in [
        stated_parameters::single_cuts_field(&inputs.parameters),
        stated_parameters::no_matched_enclosures_field(&inputs.parameters),
    ] {
        let Some(field) = field.map_err(Diagnostic::nowhere)? else {
            continue;
        };
        let refused = |words: String| {
            Diagnostic::nowhere(format!("the parameters' `{}`: {words}", field.name))
        };
        let call = field
            .statements
            .iter()
            .cloned()
            .map(stated_parameters::written)
            .collect::<Result<Vec<Stated>, String>>()
            .map_err(refused)?;
        stated = stating(inputs, None, stated, call, true).map_err(refused)?;
        fields.resize(stated.len(), field.name.clone());
    }
    Ok(stated.into_iter().zip(fields).collect())
}

/// The function that is a script's program, which the host calls once the
/// script's top level has run.
pub(crate) const PROGRAM: &str = "layout";

/// Evaluates the script of `inputs` with the layout's words and at most
/// `max_steps` steps, then calls its program, `layout()` (`PROGRAM`), `stated`
/// the statements stated before it runs, and gives what its calls recorded,
/// or the error that stopped it; and the steps that it took. The top level
/// defines the script's functions and values, and `layout()` runs the words
/// that declare, state and route (`words::layout_call`).
pub(crate) fn evaluate(
    inputs: &Inputs,
    stated: Vec<(Stated, String)>,
    max_steps: u64,
) -> (Result<Recorder, Diagnostic>, u64) {
    let layout = Layout {
        inputs,
        recorder: RefCell::new(Recorder::new(stated)),
    };
    let (outcome, steps) = procedural_host::evaluate_calling(
        &inputs.script,
        words::host_words,
        &layout,
        PROGRAM,
        max_steps,
    );
    (outcome.map(|()| layout.recorder.into_inner()), steps)
}

/// What the script of `inputs` gives, or its errors: the parameters'
/// statements' refusal, the one that stopped its run, or every failure of
/// the checks after a run that completes, in the order of the text.
pub fn run(inputs: &Inputs) -> Result<Outputs, Vec<Diagnostic>> {
    let stated = parameters_statements(inputs).map_err(|error| vec![error])?;
    let mut recorder = evaluate(inputs, stated, MAX_STEPS)
        .0
        .map_err(|error| vec![error])?;
    let mut failures = crate::stating::state_at_vias(inputs, &mut recorder);
    failures.extend(checks::check(inputs, &recorder));
    // The two checks' failures together in the order of the text, by their
    // starts, then their ends, as Stick's front end orders its diagnostics,
    // each check's own order kept among those at one place, those at no
    // place last.
    failures.sort_by_key(|failure| {
        failure
            .range
            .as_ref()
            .map_or((true, 0, 0), |range| (false, range.start, range.end))
    });
    if !failures.is_empty() {
        return Err(failures);
    }
    Ok(recorder.into_outputs())
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
