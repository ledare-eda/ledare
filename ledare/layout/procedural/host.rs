// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The layout's run of a script: its inputs, its state that its words read
//! and record into, which the run, every host's (`procedural_host`),
//! holds as the host's own, and its outputs
//! (proposals/done/procedural_layouts.md, "The host", "The interpreter").

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use buffa::Message;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use child_cells::{Child, Children};
use circuit_rust_proto::ledare::{Module, Package, module};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use expansion_rust_proto::ledare::stick::Expanded;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::{Declarations, Subcell};
use procedural_host::{Diagnostic, Host, MAX_STEPS, Script};
use rows::declarations::{instances_repr, located};
use rows::messages::native_of;
use rows::native::Native;
use starlark::any::ProvidesStaticType;
use statements::Stated;
use statements_rust_proto::ledare::Statements;
use tech::Tech;

use crate::calls::Called;
use crate::checks;
use crate::recorder::Recorder;
use crate::references;
use crate::words;

/// What a script is evaluated with: its name and text, the variant's
/// parameters, the circuit from the block's schematic, the PDK's
/// descriptor, whose rules the rows are placed by, and the cells of the
/// blocks that its rows of cells place; and of a script with subcells
/// (stick_format.md, "Subcells"; procedural_layouts.md, "Subcells"), the
/// cut that a run draws, the block's own layout or a subcell's, by its
/// part, the subcells that its rows of cells place, each its part and the
/// cells that its own drawing drew, and the block's `subcell_depth`, the
/// levels of its subcells, which the plan holds them to.
pub struct Inputs {
    script: Script,
    file: String,
    parameters: DynamicMessage,
    package: Package,
    top: usize,
    tech: Tech,
    cells: Vec<Library>,
    bindings: Option<SchematicBindings>,
    children: Option<RefCell<Children>>,
    part: Option<Part>,
    subcells: Vec<Subcell>,
    depth: usize,
    check_ports_pinned: bool,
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
            script: Script::new(script, text, parameters.clone()).reading(references::CIRCUIT),
            file: script.rsplit('/').next().unwrap_or(script).to_string(),
            parameters,
            package,
            top,
            tech,
            cells: Vec::new(),
            bindings: None,
            children: None,
            part: None,
            subcells: Vec::new(),
            depth: 1,
            check_ports_pinned: true,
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

    /// Attaches schematic instance-to-field bindings (`SchematicBindings`) so
    /// placed child instances resolve through their declared child field rather
    /// than falling back to unqualified module matching.
    pub fn with_bindings(self, bindings: SchematicBindings) -> Inputs {
        Inputs {
            bindings: Some(bindings),
            ..self
        }
    }

    /// Attaches field-keyed child bindings (`Children`) alongside cell libraries
    /// so placed child instances validate their selected field, module, PDK,
    /// PDK descriptor digest, target label, and checked physical interfaces
    /// during placement.
    pub fn with_children(self, mut children: Children) -> Inputs {
        children.set_pdk_rules_digest(physical_interface::sha256_hex(
            &self.tech.pdk().encode_to_vec(),
        ));
        Inputs {
            children: Some(RefCell::new(children)),
            ..self
        }
    }

    /// The inputs given `subcells`, the subcells that the rows of cells of
    /// the cut that a run draws place, each its part, as the plan wrote it,
    /// and the cells that its own drawing drew, as Stick's rows step is
    /// given them (place_rows' `--subcells` and `--subcell-cells`, or a
    /// `--callee` each): of the block's own layout, its level 1's; of a
    /// subcell's, those that it calls. The rows' placement places each as
    /// its cell, sorted by name (`PlaceRequest.subcells`). None where the
    /// cut places none.
    pub fn with_subcells(self, mut subcells: Vec<Subcell>) -> Inputs {
        subcells.sort_by(|a, b| subcell_name(a).cmp(subcell_name(b)));
        Inputs { subcells, ..self }
    }

    /// The inputs whose run draws the subcell of `part`, as the plan wrote
    /// its part, by calling its function, rather than the block's own
    /// layout, `layout()`.
    pub fn of_subcell(self, part: Part) -> Inputs {
        Inputs {
            part: Some(part),
            ..self
        }
    }

    /// The inputs of a block whose `subcell_depth` is `depth`, the levels
    /// of its script's subcells that its build draws, which the plan holds
    /// them to: 1 where it is left out, where no subcell places another.
    pub fn with_depth(self, depth: usize) -> Inputs {
        Inputs { depth, ..self }
    }

    /// These inputs without the block-level check that every port of the
    /// module is exported: for partial-layout unit fixtures checked against
    /// a shared circuit.
    pub fn without_port_pin_check(self) -> Inputs {
        Inputs {
            check_ports_pinned: false,
            ..self
        }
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

    /// Why a script can't name `net`: a net that the block's module
    /// hasn't, in the words of every step that finds such a net, "blk has
    /// no net 'zz'" (`statements::net_problem`; decisions/routing.md, "A net
    /// that the schematic hasn't is refused in one wording, ..."), a
    /// subcell's of the block's whole module, as Stick's front end reads
    /// it; None for one of its nets.
    pub(crate) fn net_problem(&self, net: &str) -> Option<String> {
        statements::net_problem(self.module(), &self.module().name, net)
    }

    /// The PDK's rules.
    pub(crate) fn tech(&self) -> &Tech {
        &self.tech
    }

    /// The cells of the blocks that the rows of cells place.
    #[cfg(test)]
    pub(crate) fn cells(&self) -> &[Library] {
        &self.cells
    }

    /// Resolves placed child instances in `declarations` through `bindings`
    /// (`SchematicBindings.instances -> child_field -> Children::of_field`)
    /// whenever `bindings` or field-keyed `children` are attached; otherwise
    /// returns `self.cells` directly.
    pub(crate) fn resolve_placed_cells(
        &self,
        declarations: &Declarations,
    ) -> Result<
        (
            Vec<Library>,
            Vec<placement_rust_proto::ledare::rows::ChildInterface>,
        ),
        String,
    > {
        if self.bindings.is_none() && self.children.is_none() {
            return Ok((self.cells.clone(), Vec::new()));
        }
        let mut fallback;
        let mut borrowed;
        let children: &mut Children = match &self.children {
            Some(cell) => {
                borrowed = cell.borrow_mut();
                &mut borrowed
            }
            None => {
                fallback = Children::new(self.cells.iter().map(|lib| {
                    Child::new(
                        lib.clone(),
                        lib.encode_to_vec(),
                        format!("{}'s layout", lib.top),
                    )
                }));
                &mut fallback
            }
        };
        let top_module = self.module();
        let name = top_module.name.as_str();
        let pdk = self.tech.pdk().name.as_str();
        let modules: HashMap<&str, &str> = match &top_module.body {
            Some(module::Body::Netlist(netlist)) => netlist
                .instances
                .iter()
                .map(|i| (i.name.as_str(), i.module.as_str()))
                .collect(),
            _ => HashMap::new(),
        };
        let mut found: Vec<(String, usize)> = Vec::new();
        for row in declarations.frames.iter().flat_map(|frame| &frame.rows) {
            let Native::Instances(insts) = native_of(row) else {
                continue;
            };
            for instance in insts.names() {
                let Some(&of) = modules.get(instance.as_str()) else {
                    continue;
                };
                let resolved = if let Some(bindings) = self.bindings.as_ref() {
                    let Some(ib) = bindings.instances.iter().find(|ib| ib.name == instance) else {
                        return Err(format!(
                            "{name}: {}",
                            located(
                                &insts.source,
                                &format!(
                                    "{}: {instance} ({of}): schematic bindings do not declare an \
                                     instance entry for `{instance}`",
                                    instances_repr(&insts)
                                )
                            )
                        ));
                    };
                    if children.has_field_bindings() && !ib.child_field.is_empty() {
                        children.of_field(&instance, &ib.child_field, of, pdk)
                    } else {
                        children.of_module(&instance, of, pdk)
                    }
                } else {
                    children.of_module(&instance, of, pdk)
                }
                .map_err(|error| {
                    format!(
                        "{name}: {}",
                        located(
                            &insts.source,
                            &format!("{}: {error}", instances_repr(&insts))
                        )
                    )
                })?;
                match found.iter_mut().find(|(n, _)| *n == instance) {
                    Some(entry) => entry.1 = resolved,
                    None => found.push((instance, resolved)),
                }
            }
        }
        let mut tops: Vec<(&str, &str, &Library)> = Vec::new();
        let mut resolved_cells = Vec::new();
        let mut child_interfaces = Vec::new();
        for (instance, at) in &found {
            let child = children.child(*at);
            let Some(library) = child.library() else {
                return Err(format!("{}: its cells were refused", child.source()));
            };
            if let Some(iface) = child.interface()
                && !iface.identity.as_option().is_none_or(|id| id.unchecked)
            {
                child_interfaces.push(placement_rust_proto::ledare::rows::ChildInterface {
                    instance: instance.clone(),
                    interface: buffa::MessageField::some(iface.clone()),
                    ..Default::default()
                });
            }
            if let Some(&(_, prev_label, prev_lib)) =
                tops.iter().find(|(t, _, _)| *t == child.top())
            {
                if prev_lib != library {
                    return Err(format!(
                        "{name}: {instance}: the cells given of its module, {}, differ, from \
                         {prev_label} and from {}, and a layout holds one cell of a name: two \
                         different cells are named {}",
                        child.top(),
                        child.label(),
                        child.top()
                    ));
                }
                continue;
            }
            tops.push((child.top(), child.label(), library));
            resolved_cells.push(library.clone());
        }
        child_interfaces.sort_by(|a, b| a.instance.cmp(&b.instance));
        Ok((resolved_cells, child_interfaces))
    }

    /// The script, as every host runs it.
    pub(crate) fn as_script(&self) -> &Script {
        &self.script
    }

    /// The part of the subcell that a run draws, None where it draws the
    /// block's own layout.
    pub(crate) fn part(&self) -> Option<&Part> {
        self.part.as_ref()
    }

    /// The subcells that the rows of cells of the cut that a run draws
    /// place, sorted by name.
    pub(crate) fn subcells(&self) -> &[Subcell] {
        &self.subcells
    }

    /// The subcell named `name` among those that the rows of cells place.
    pub(crate) fn subcell(&self, name: &str) -> Option<&Subcell> {
        self.subcells.iter().find(|s| subcell_name(s) == name)
    }

    /// The block's `subcell_depth`.
    pub(crate) fn depth(&self) -> usize {
        self.depth
    }

    /// Whether the block's own layout must export every port of its module.
    pub(crate) fn check_ports_pinned(&self) -> bool {
        self.check_ports_pinned
    }

    /// What a run calls: the block's own layout's program, `layout()`
    /// (`PROGRAM`), or the call of the subcell whose part it draws, its
    /// function with the arguments that its part records; or why the part
    /// records no such call.
    pub(crate) fn entry(&self) -> Result<Entry, String> {
        match &self.part {
            None => Ok(Entry::Program),
            Some(part) => Called::of_part(part).map(Entry::Subcell),
        }
    }
}

/// What a run calls once the script's top level has run: the block's own
/// layout's program, `layout()`, or a subcell's call, its function with its
/// arguments (calls.rs).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entry {
    Program,
    Subcell(Called),
}

/// The name of `subcell`, its part's.
pub(crate) fn subcell_name(subcell: &Subcell) -> &str {
    subcell
        .part
        .as_option()
        .map_or("", |part| part.name.as_str())
}

/// What a run does: draws the cut whose function it calls, to its end; or
/// plans it, stopping the function at its `place_rows`, which records the
/// rows that it takes (plan.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Draw,
    Plan,
}

/// What a run gives: what Stick's first three steps give of a diagram, so
/// that the drawing step reads a script's as it reads a diagram's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outputs {
    /// The rows' declarations, one frame of no name, or frames side by
    /// side, each named, with the gaps between them and their alignment,
    /// with the meets and the line-ups between its rows of cells and the
    /// groups of their instances whose fill exclusions merge, as
    /// `place_rows` writes them.
    pub declarations: Declarations,
    /// The statements that the rows draw by, as stated before the rows were
    /// placed: the parameters' first.
    pub statements: Statements,
    /// The rows as placed.
    pub rows: Rows,
    /// The routing IR and the layout's statements, each name's provenance,
    /// the abutting edges, the pins' places and whether the layout asks for
    /// fill mirrored across the middle row, of rows of cells
    /// the pins passed through, the meets and the fill's exclusions, and
    /// the cells' pins that a correspondence lists as having no image
    /// (`unpaired`); of frames side by side, each frame's name and place
    /// (`frames`), without the tracks and columns that a diagram's index
    /// holds, as a script has none, and `freed` empty.
    pub expanded: Expanded,
}

/// The layout's state during a run, the host's own, which the run's
/// [`Host`] holds: the inputs, what the run does, whether the function that
/// it calls is a subcell's rather than `layout()`, what the words recorded,
/// and whether a plan's `place_rows` stopped the function.
#[derive(ProvidesStaticType)]
pub(crate) struct Layout<'a> {
    pub inputs: &'a Inputs,
    pub mode: Mode,
    pub subcell: bool,
    pub recorder: RefCell<Recorder>,
    pub stopped: Cell<bool>,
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
        // A subcell's run, whose statement of the same metal may name part
        // of a matched group.
        cut: inputs.part().is_some(),
    }
}

/// What the statements' check raised, as `Layout.state` raised it
/// (`Raising::python`): its class and its words, as a traceback's last line
/// says them, which the caller says at the call's place.
fn raised(raised: statements::Raised) -> String {
    let (class, words) = raised.raising().python();
    format!("{class}: {words}")
}

/// The statements of the layout of `inputs` once `call` is stated on it,
/// `before` those stated already, with `rows` placed, None before they
/// are, and nothing drawn but them (`Layout.state`, `statements::stating`),
/// with the images' checks where `images` is true, else without them, for
/// the checks after the run: refused in the words of its check, which name
/// the block's module, or what the check raised, its class and its words
/// (`raised`).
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
    stated.unwrap_or_else(|failure| Err(raised(failure)))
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
        Err(failure) => Some((stated.len().saturating_sub(1), raised(failure))),
    }
}

/// The parameters' statements, stated before the script draws: its single
/// cuts and its matched devices' least enclosures, found by their messages'
/// types (`stated_parameters`), each field's a call of its own, so that
/// what refuses one names its field, on the layout before the script runs.
/// Refused at no place of the script's: a message with two fields of
/// either, a statement that its own check refuses, or one that the
/// layout's check refuses. The plan states them before each cut's
/// function too (plan.rs), whole; a run that draws states its own
/// drawing's alone (plan.rs, `drawn_statements`), as a stick diagram's
/// drawing states the parameters' least enclosures before its rows.
pub(crate) fn parameters_statements(inputs: &Inputs) -> Result<Vec<(Stated, String)>, Diagnostic> {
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
/// `max_steps` steps, then calls its program, `layout()` (`PROGRAM`), or the
/// subcell's function whose part `inputs` give, `stated` the statements
/// stated before it runs, and gives what its calls recorded, or the error
/// that stopped it; and the steps that it took. The top level defines the
/// script's functions and values, and the function that it calls runs the
/// words that declare, state and route (`words::layout_call`).
pub(crate) fn evaluate(
    inputs: &Inputs,
    stated: Vec<(Stated, String)>,
    max_steps: u64,
) -> (Result<Recorder, Diagnostic>, u64) {
    match inputs.entry() {
        Ok(entry) => evaluate_as(inputs, &entry, Mode::Draw, stated, max_steps),
        Err(why) => (Err(Diagnostic::nowhere(why)), 0),
    }
}

/// [`evaluate`] of `entry`, the program or a subcell's call, the run doing
/// what `mode` says: where it plans, the function's `place_rows` stops it,
/// which the run gives as done, what the function recorded up to it among
/// it.
pub(crate) fn evaluate_as(
    inputs: &Inputs,
    entry: &Entry,
    mode: Mode,
    stated: Vec<(Stated, String)>,
    max_steps: u64,
) -> (Result<Recorder, Diagnostic>, u64) {
    let layout = Layout {
        inputs,
        mode,
        subcell: *entry != Entry::Program,
        recorder: RefCell::new(Recorder::new(stated)),
        stopped: Cell::new(false),
    };
    let call_label = match entry {
        Entry::Program => format!("{PROGRAM}()"),
        Entry::Subcell(called) => called.calling.repr(),
    };
    let what = match entry {
        Entry::Program => "the script's program returns None or `interface(...)`",
        Entry::Subcell(_) => "a function that the host calls returns None or `interface(...)`",
    };
    let on_return =
        |host: &Host<'_>, returned: starlark::values::Value<'_>| -> Result<(), Diagnostic> {
            if returned.is_none() {
                return Ok(());
            }
            if let Some(iface) = crate::interface::InterfaceValue::from_value(returned) {
                Layout::of(host).recorder.borrow_mut().returned_interface = Some(iface.id);
                return Ok(());
            }
            Err(Diagnostic::nowhere(format!(
                "`{call_label}` returns {}: {what}",
                procedural_host::described(returned)
            )))
        };
    let (outcome, steps) = match entry {
        Entry::Program => procedural_host::evaluate_calling_with_return(
            &inputs.script,
            words::host_words,
            &layout,
            PROGRAM,
            max_steps,
            on_return,
        ),
        Entry::Subcell(called) => procedural_host::evaluate_call_with_return(
            &inputs.script,
            words::host_words,
            &layout,
            &called.calling,
            max_steps,
            on_return,
        ),
    };
    let outcome = match outcome {
        Err(_) if layout.stopped.get() => Ok(()),
        outcome => outcome,
    };
    (outcome.map(|()| layout.recorder.into_inner()), steps)
}

/// What the script of `inputs` gives, or its errors: the parameters'
/// statements' refusal, the one that stopped its run, or every failure of
/// the checks after a run that completes, in the order of the text. A run
/// of a subcell's function (`Inputs::of_subcell`) plans the script's call
/// tree first, holding the subcell to its planned part, and is checked too,
/// once its function has run, against the tree that the plan found: its
/// exports exactly its part's ports, and none of its statements that a
/// subcell may not state (plan.rs, `check_ran`).
pub fn run(inputs: &Inputs) -> Result<Outputs, Vec<Diagnostic>> {
    let planned = match inputs.part() {
        Some(part) => Some(crate::plan::planned_cut(inputs, part)?),
        None => None,
    };
    let stated = parameters_statements(inputs).map_err(|error| vec![error])?;
    // Of a script with subcells, the run's own drawing's: a single cuts'
    // statement that names vias stated where they are drawn alone.
    let stated = crate::plan::drawn_statements(inputs, stated, planned.as_ref())?;
    let mut recorder = evaluate(inputs, stated, MAX_STEPS)
        .0
        .map_err(|error| vec![error])?;
    let mut failures = crate::stating::state_at_vias(inputs, &mut recorder);
    failures.extend(crate::interface::finalize(inputs, &mut recorder));
    failures.extend(checks::check(inputs, &recorder));
    failures.extend(crate::frames::check(inputs, &recorder));
    failures.extend(crate::centroids::check(inputs, &recorder));
    failures.extend(crate::feet::check(inputs, &recorder));
    failures.extend(crate::landings::check(inputs, &recorder));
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
    // A subcell's cut's, after them, in the order of the rules, as Stick's
    // front end holds the call tree's after each diagram's own checks.
    if let Some(planned) = &planned {
        failures.extend(crate::plan::check_ran(planned, &recorder));
    }
    if failures.is_empty() {
        failures.extend(checks::ports_pinned(inputs, &recorder));
    }
    if !failures.is_empty() {
        return Err(failures);
    }
    let mut outputs = recorder.into_outputs();
    if let Some(planned) = &planned {
        outputs.expanded.subcell_path = crate::plan::own_path(planned);
    }
    Ok(outputs)
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
