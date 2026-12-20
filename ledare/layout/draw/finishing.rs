// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The drawing program's `finish` (proposals/done/layout_in_rust.md, step 6d):
//! `Layout.finish`'s checks over step 5's state, in the order of its crate
//! (`finish_order`), each the Python's `_Finishing`'s step, its own code
//! for it, on the drawn cell and the cells that it places, as the program
//! holds them: the cell's `Geometry`, and each placed cell's tree, of its
//! block's cells or its subcell's (`Hierarchy`). The checks' logic is the
//! crates' of `finish/` that the Python calls through its extension
//! (step 3); what this holds is the Python's glue around them, each step's
//! reading of the layout and its words.
//!
//! It runs the checks, G13's finishing (`relax`) among them on a PDK that
//! relaxes least-width lines (`relaxed`): where a check finds a problem,
//! the layout refused in `finish`'s words; else the records (`records`),
//! the subcells' flatten among them, after which the cell is finished.

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::Message;
use cell_rust_proto::ledare::{DrawnUnits, Geometry, Placement, cell};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Device, Module, device, intent, module, port};
use draw_inputs::{Failure, Inputs, raised};
use draw_rows::{Drawing, Object};
use finish_order::{Fact, Finish, Step};
use geometry::{Rect, Transform};
use part_rust_proto::ledare::stick::Part;
use statements::Stated;

#[path = "finishing_cells.rs"]
pub mod cells;
#[path = "finishing_checks.rs"]
mod checks;
#[path = "finishing_files.rs"]
mod files;
#[path = "finishing_records.rs"]
mod records;
#[path = "finishing_relaxed.rs"]
mod relaxed;
#[path = "finishing_techniques.rs"]
mod techniques_checks;
#[path = "finishing_units.rs"]
mod units;

#[cfg(test)]
#[path = "finishing_tests.rs"]
mod tests;

pub use cells::{Flat, PinAt};
pub use files::Written;
pub use relaxed_room::{CheckedAbutment, EligibleEnd, KeepOff};

/// A cut or obstacle shape as `Finishing::relax` passes it to
/// `relaxed_pads::end_pads`: its layer, rectangle, net, drawing scope ("" for
/// the cell's own), and source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadShape {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
    pub scope: String,
    pub source: i32,
}

impl From<&relaxed_pads::Scoped> for PadShape {
    fn from(s: &relaxed_pads::Scoped) -> Self {
        Self {
            layer: s.shape.layer.clone(),
            rect: s.shape.rect,
            net: s.shape.net.clone(),
            scope: s.scope.clone(),
            source: s.source,
        }
    }
}

/// The scoped cuts and obstacles that one of G13's two `end_pads` passes
/// (`Reading::Enclosures`, then `Reading::EndPads`) reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadPass {
    pub cuts: Vec<PadShape>,
    pub obstacles: Vec<PadShape>,
}

/// What `finish` found: each check that ran, in its order, with the
/// problems that it found; the refusal's words where any found one; and
/// the step at which it stopped: the last record, `freeze`, where every
/// check passed and the cell is finished; "refuse", where the checks
/// refused the layout; or the check or record that failed, as the
/// Python's raised. Of a step that the Python refused as another class
/// than LayoutError itself, that class (`class`, "" otherwise), which the
/// program's failure's record names (draw_failure.proto's
/// `refusal_class`).
#[derive(Debug, Default, PartialEq)]
pub struct Checked {
    /// What `draw` writes of the cell, where `finish` finished it.
    pub written: Option<Written>,
    pub steps: Vec<(&'static str, Vec<String>)>,
    pub refusal: Option<String>,
    pub terminal: &'static str,
    pub class: &'static str,
    /// How many frames `stated_techniques` passed to
    /// `techniques::stated_metal::uncleared_rows` (only frames that state at
    /// least one `clear` statement).
    pub clearance_checks: usize,
}

/// Why `finish`'s steps stopped: a step that failed, as the Python's
/// raised, a check's refusal of the cell at once among them, a LayoutError's
/// (`Failed`), or of another class, which the step said after its banner
/// too (`RaisedAs`, its class and its words); or the checks refused the
/// layout, with its words.
#[derive(Debug)]
pub enum Stop {
    Failed(Failure),
    RaisedAs(&'static str, String),
    Refused(String),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Stop {
        Stop::Failed(failure)
    }
}

/// A cell that the drawn cell places: its instance's name, where it stands,
/// its cell's tree, whose top, 0, is the cell, and the part of the subcell
/// whose own drawing drew it, None for a block's cells.
pub struct Placed<'t> {
    pub name: String,
    pub transform: Transform,
    pub tree: &'t Tree,
    pub part: Option<&'t Part>,
}

impl Placed<'_> {
    /// Whether the cell is a subcell's own drawing's (`Cell.subcell`).
    pub fn subcell(&self) -> bool {
        self.part.is_some()
    }
}

/// The block's module, the circuit's top.
fn top(inputs: &Inputs) -> Result<&Module, Failure> {
    let package = &inputs.package;
    package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| Failure::Unread(format!("the circuit has no module {}", package.top)))
}

/// The netlist's devices, instances and intents of `module`, none where its
/// body is another.
pub fn netlist(module: &Module) -> Option<&circuit_rust_proto::ledare::Netlist> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}

pub fn devices(module: &Module) -> &[Device] {
    netlist(module).map_or(&[], |n| n.devices.as_slice())
}

pub fn instances(module: &Module) -> &[circuit_rust_proto::ledare::Instance] {
    netlist(module).map_or(&[], |n| n.instances.as_slice())
}

pub fn intents(module: &Module) -> &[circuit_rust_proto::ledare::Intent] {
    netlist(module).map_or(&[], |n| n.intents.as_slice())
}

/// A placement's transform.
pub fn transform_of(p: &Placement) -> Transform {
    Transform {
        x: p.x,
        y: p.y,
        rotation: p.rotation,
        mirror: p.mirror,
    }
}

/// `finish` run over `drawing`, the drawn cell of `inputs`, in
/// `finish_order`'s order, each `_Finishing`'s step, its checks and, where
/// they passed, its records: what the checks found, the refusal's words
/// where they found a problem, and where it stopped; and the failure of a
/// step that failed as the Python's raised, after which no step ran.
pub fn checked(drawing: &mut Drawing, inputs: &mut Inputs) -> (Checked, Option<Failure>) {
    checked_with_abutment(drawing, inputs, None)
}

/// Like [`checked`], enforcing an explicit checked-interface abutting-edge
/// exemption policy when `checked_abutment` is `Some`.
pub fn checked_with_abutment(
    drawing: &mut Drawing,
    inputs: &mut Inputs,
    checked_abutment: Option<CheckedAbutment>,
) -> (Checked, Option<Failure>) {
    match checking(drawing, inputs, false, checked_abutment) {
        Ok((checked, failure, _)) => (checked, failure),
        Err(failure) => (Checked::default(), Some(failure)),
    }
}

/// Computes the cell's pre-finishing bounding box before G13 relaxation runs,
/// returning `Ok(None)` when no shapes exist yet.
pub fn pre_relax_bbox(drawing: &mut Drawing, inputs: &mut Inputs) -> Result<Option<Rect>, Failure> {
    with_finishing(drawing, inputs, None, |steps| match steps.bbox() {
        Ok(rect) => Ok(Some(rect)),
        Err(Stop::Failed(failure)) => Err(failure),
        Err(Stop::RaisedAs(_, _)) | Err(Stop::Refused(_)) => Ok(None),
    })
}

/// Like [`checked`], also returning the scoped cuts and obstacles passed into
/// each of G13's `end_pads` calls (`Reading::Enclosures`, then
/// `Reading::EndPads`): for tests that hold both passes' cut and obstacle
/// ownership directly.
pub fn checked_pad_passes(
    drawing: &mut Drawing,
    inputs: &mut Inputs,
) -> (Checked, Option<Failure>, Vec<PadPass>) {
    match checking(drawing, inputs, true, None) {
        Ok(found) => found,
        Err(failure) => (Checked::default(), Some(failure), Vec::new()),
    }
}

/// Runs `run` with a `Finishing` initialised with the trees of the cells that
/// `drawing` places (both child blocks and subcells).
fn with_finishing<T>(
    drawing: &mut Drawing,
    inputs: &mut Inputs,
    checked_abutment: Option<CheckedAbutment>,
    run: impl FnOnce(&mut Finishing<'_, '_>) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let module = top(inputs)?.clone();
    let pdk = inputs.tech.pdk().name.clone();
    // The trees of the cells that the drawn cell places, a block's of its
    // module's among the children, made first; a subcell's of its cells.
    let mut children: Vec<Option<usize>> = Vec::new();
    let mut owned: Vec<(usize, Tree)> = Vec::new();
    let modules: HashMap<&str, &str> = instances(&module)
        .iter()
        .map(|i| (i.name.as_str(), i.module.as_str()))
        .collect();
    for (k, p) in drawing.cell.placements.iter().enumerate() {
        let subcell = inputs
            .subcells
            .iter()
            .find(|s| s.part.as_option().is_some_and(|part| part.name == p.name));
        match subcell {
            Some(subcell) => {
                let library = subcell.cells.as_option().cloned().unwrap_or_default();
                let tree = Tree::read(library.encode_to_vec())
                    .map_err(|refusal| Failure::Unread(format!("{}: {refusal}", p.name)))?;
                owned.push((k, tree));
                children.push(None);
            }
            None => {
                let of = modules.get(p.name.as_str()).copied().unwrap_or_default();
                let at = draw_rows::row_cells::resolve_child_instance(
                    &p.name,
                    of,
                    &pdk,
                    inputs.bindings.as_ref(),
                    &mut inputs.children,
                )
                .map_err(Failure::Refused)?;
                inputs
                    .children
                    .tree(at)
                    .map_err(|refusal| Failure::Unread(format!("{}: {refusal}", p.name)))?;
                children.push(Some(at));
            }
        }
    }
    let inputs: &Inputs = inputs;
    let mut placed = Vec::new();
    for (k, p) in drawing.cell.placements.iter().enumerate() {
        let (tree, part) = match children[k] {
            Some(at) => (
                inputs
                    .children
                    .made(at)
                    .ok_or_else(|| Failure::Unread(format!("{}: no cells", p.name)))?,
                None,
            ),
            None => {
                let tree = owned
                    .iter()
                    .find(|(at, _)| *at == k)
                    .map(|(_, tree)| tree)
                    .ok_or_else(|| Failure::Unread(format!("{}: no cells", p.name)))?;
                let part = inputs
                    .subcells
                    .iter()
                    .filter_map(|s| s.part.as_option())
                    .find(|part| part.name == p.name);
                (tree, part)
            }
        };
        placed.push(Placed {
            name: p.name.clone(),
            transform: transform_of(p),
            tree,
            part,
        });
    }
    let name = module.name.clone();
    // The cell that each placement places, the top of its tree, which the
    // flatten changes.
    let cells = placed.iter().map(|p: &Placed<'_>| (p.tree, 0)).collect();
    let mut steps = Finishing {
        drawing,
        inputs,
        module: &module,
        name,
        placed,
        found: Vec::new(),
        at: "",
        elsewhere: HashMap::new(),
        areas: Vec::new(),
        junctions: None,
        stacks: Vec::new(),
        well_nets: Vec::new(),
        cells,
        pad_passes: None,
        clearance_checks: 0,
        drawn_units: Vec::new(),
        plated: Vec::new(),
        checked_abutment,
        relaxed_origins: HashMap::new(),
    };
    run(&mut steps)
}

/// `checked`, a failure before the first step the error.
fn checking(
    drawing: &mut Drawing,
    inputs: &mut Inputs,
    record_pads: bool,
    checked_abutment: Option<CheckedAbutment>,
) -> Result<(Checked, Option<Failure>, Vec<PadPass>), Failure> {
    with_finishing(drawing, inputs, checked_abutment, |steps| {
        if record_pads {
            steps.pad_passes = Some(Vec::new());
        }
        let name = steps.name.clone();
        let ended = finish_order::finish(&name, steps);
        let pad_passes = steps.pad_passes.take().unwrap_or_default();
        let written = ended.is_ok().then(|| steps.written());
        let mut checked = Checked {
            steps: std::mem::take(&mut steps.found),
            refusal: None,
            terminal: steps.at,
            written,
            class: "",
            clearance_checks: steps.clearance_checks,
        };
        Ok(match ended {
            Ok(()) => (checked, None, pad_passes),
            Err(Stop::Refused(words)) => {
                checked.refusal = Some(words);
                checked.terminal = "refuse";
                (checked, None, pad_passes)
            }
            Err(Stop::Failed(failure)) => (checked, Some(failure), pad_passes),
            Err(Stop::RaisedAs(class, words)) => {
                checked.class = class;
                (checked, Some(Failure::Refused(words)), pad_passes)
            }
        })
    })
}

/// `finish`'s steps over the drawing (`_Finishing`), and what later steps
/// read of earlier ones: what the subcells own, the areas excluded from
/// fill, the junctions stated forward-biased, the cell assembled with its
/// subcells, the rows' stacks and the n-wells' nets.
pub struct Finishing<'a, 't> {
    pub drawing: &'a mut Drawing,
    pub inputs: &'t Inputs,
    pub module: &'a Module,
    pub name: String,
    pub placed: Vec<Placed<'t>>,
    /// Each check run, with what it found.
    found: Vec<(&'static str, Vec<String>)>,
    /// The step that runs, or the last that ran.
    at: &'static str,
    /// Each device and instance that a subcell that the cell places owns,
    /// with the subcell's instance.
    elsewhere: HashMap<String, String>,
    /// The areas stated fill-sensitive, each with its statement, its members
    /// and its reason.
    areas: Vec<(checks::Exclusion, Rect)>,
    junctions: Option<Vec<String>>,
    stacks: Vec<checks::Stack>,
    well_nets: Vec<(Rect, String)>,
    /// The cell that each of the cell's placements places, in their order:
    /// its tree and its place there.
    cells: Vec<(&'t Tree, usize)>,
    /// When `Some`, records the cuts and obstacles passed to each G13
    /// `end_pads` call (`checked_pad_passes`).
    pub(crate) pad_passes: Option<Vec<PadPass>>,
    /// How many frames `stated_techniques` checked with `uncleared_rows`.
    pub(crate) clearance_checks: usize,
    /// The top plates of the module's capacitors that the drawing draws,
    /// its own and its subcells' records, each pool of capacitors that a
    /// plate can't tell apart with its count, as `fingers` counted them,
    /// which a subcell's own drawing records in its cell (`Geometry.units`).
    drawn_units: Vec<DrawnUnits>,
    /// Each of those capacitors with the units that it draws, a pool's
    /// plates dealt to its capacitors by their counts in the drawing's plan,
    /// as `fingers` checked them: what the drawing's tally of devices
    /// (`Own::drawn`) holds of them, for the golden drawing, in place of its
    /// rows' patterns' and its subcells' parts'.
    plated: Vec<(String, i64)>,
    /// When `Some`, gates the abutting-edge margin exemption for checked
    /// blocks and checked private subcells on offered mating ends and
    /// unexported local meeting wires.
    pub(crate) checked_abutment: Option<CheckedAbutment>,
    /// Originating pre-finishing conductor rectangles for G13 additions
    /// (`relaxed_strip == true`), keyed by `(layer, added_rect, net)`.
    pub(crate) relaxed_origins: HashMap<(String, Rect, String), Vec<Rect>>,
}

impl Finishing<'_, '_> {
    /// The PDK's layout rules (`Tech.rules`).
    pub fn rules(&self) -> &pdk_rust_proto::ledare::LayoutRules {
        use buffa::DefaultInstance;
        self.inputs
            .tech
            .pdk()
            .layout
            .as_option()
            .unwrap_or_else(|| pdk_rust_proto::ledare::LayoutRules::default_instance())
    }

    /// The part of the subcell whose own drawing this is, if it is one.
    pub fn part(&self) -> Option<&Part> {
        self.inputs.part.as_ref()
    }

    /// Whether the layout draws or places the device or instance `name`
    /// (`Layout._owns`): every one, but in a subcell's own drawing those
    /// that its part owns.
    pub fn owns(&self, name: &str) -> bool {
        match self.part() {
            None => true,
            Some(part) => {
                part.devices.iter().any(|d| d == name) || part.instances.iter().any(|i| i == name)
            }
        }
    }

    /// The cell's name (`Cell.name`): the block's, or of a subcell's own
    /// drawing the block's and the subcell's.
    pub fn cell_name(&self) -> String {
        match self.part() {
            None => self.name.clone(),
            Some(part) => format!("{}/{}", self.name, part.name),
        }
    }

    /// The statements stated, in their order.
    pub fn stated(&self) -> impl Iterator<Item = &Stated> {
        self.drawing
            .statements
            .records()
            .iter()
            .filter_map(|r| match &r.object {
                Object::Stated(s) => Some(s),
                _ => None,
            })
    }

    /// The edges that the block's ports declare, by port, as their words:
    /// none in a subcell's own drawing (`Layout.edges`).
    pub fn edges(&self) -> Vec<(String, &'static str)> {
        if self.part().is_some() {
            return Vec::new();
        }
        self.module
            .ports
            .iter()
            .filter_map(|p| {
                let word = match p.edge.as_known()? {
                    port::Edge::TOP => "top",
                    port::Edge::BOTTOM => "bottom",
                    port::Edge::LEFT => "left",
                    port::Edge::RIGHT => "right",
                    _ => return None,
                };
                Some((p.name.clone(), word))
            })
            .collect()
    }

    /// The ports that the layout pins (`Layout._ports`): the module's, or a
    /// subcell's part's.
    pub fn ports(&self) -> Vec<String> {
        match self.part() {
            None => self.module.ports.iter().map(|p| p.name.clone()).collect(),
            Some(part) => part.ports.clone(),
        }
    }

    /// The schematic's MOSFETs, by name, the last of a name's.
    pub fn mosfets(&self) -> Vec<(String, circuit_rust_proto::ledare::Mosfet)> {
        let mut found: Vec<(String, circuit_rust_proto::ledare::Mosfet)> = Vec::new();
        for d in devices(self.module) {
            if let Some(device::Kind::Mosfet(m)) = &d.kind {
                match found.iter_mut().find(|(name, _)| *name == d.name) {
                    Some(held) => held.1 = (**m).clone(),
                    None => found.push((d.name.clone(), (**m).clone())),
                }
            }
        }
        found
    }

    /// The junctions that the block states forward-biased, of those that
    /// the cell owns and no subcell does, read once (`_stated_junctions`).
    pub(crate) fn stated_junctions(&mut self) -> &[String] {
        if self.junctions.is_none() {
            let mut found: Vec<String> = Vec::new();
            for intent in intents(self.module) {
                if let Some(intent::Kind::ForwardBiased(f)) = &intent.kind
                    && !self.elsewhere.contains_key(&f.device)
                    && self.owns(&f.device)
                    && !found.contains(&f.device)
                {
                    found.push(f.device.clone());
                }
            }
            found.sort();
            self.junctions = Some(found);
        }
        self.junctions.as_deref().unwrap_or_default()
    }

    /// The dummy switches that the schematic states, of a subcell's own
    /// drawing those whose dummy and switch it both owns.
    fn switches(&self) -> Vec<circuit_rust_proto::ledare::DummySwitch> {
        intents(self.module)
            .iter()
            .filter_map(|intent| match &intent.kind {
                Some(intent::Kind::DummySwitch(s))
                    if self.owns(&s.dummy) && self.owns(&s.switch) =>
                {
                    Some((**s).clone())
                }
                _ => None,
            })
            .collect()
    }

    /// Whether the cell or a cell placed in it, at any depth, draws a shape
    /// on `layer` (`_draws`).
    fn draws(&self, layer: &str) -> bool {
        self.drawing.cell.shapes.iter().any(|s| s.layer == layer)
            || self.placed.iter().any(|p| cells::draws(p.tree, 0, layer))
    }
}

impl Finish for Finishing<'_, '_> {
    type Error = Stop;

    fn holds(&mut self, fact: Fact) -> Result<bool, Stop> {
        let rules = self.rules();
        Ok(match fact {
            Fact::FillExclusionLimit => {
                !rules.fill_exclusion.is_empty() && rules.fill_exclusion_limit.is_set()
            }
            Fact::ForwardBiased => !self.stated_junctions().is_empty(),
            Fact::LatchupMark => !rules.latchup_mark.is_empty(),
            Fact::SecondRing => rules.second_ring.is_set(),
            Fact::DrawsMark => {
                let layer = rules.latchup_mark.clone();
                self.draws(&layer)
            }
            Fact::Relaxed => rules.relaxed_line_width_percent.is_some(),
            Fact::Intervening => rules
                .intervening_rows
                .as_option()
                .is_some_and(|r| !r.markers.is_empty()),
            Fact::NoStraddle => rules.capacitors.iter().any(|c| !c.no_straddle.is_empty()),
            Fact::SharedPlate => rules.capacitors.iter().any(|c| c.shared_plate.is_set()),
            Fact::WideStubs => rules.layers.iter().any(|l| l.wide_stubs.to_i32() != 0),
            Fact::MosMarkers => !rules.mos_markers.is_empty(),
            Fact::Block => self.part().is_none(),
            Fact::Abutting => !self.drawing.own.abutting.is_empty(),
            Fact::NativeRows => self.drawing.rows.native.is_some(),
            Fact::Stated => self.stated().next().is_some(),
            Fact::Spaced => self.stated().any(|s| matches!(s, Stated::Spaced(_))),
            Fact::Widened => self.stated().any(|s| matches!(s, Stated::Widened(_))),
            Fact::SameMetal => self.stated().any(|s| matches!(s, Stated::SameMetal(_))),
            Fact::Switches => !self.switches().is_empty(),
        })
    }

    fn run(&mut self, step: Step) -> Result<Vec<String>, Stop> {
        self.at = step.0;
        if finish_order::RECORDS.contains(&step) {
            self.record(step.0)?;
            return Ok(Vec::new());
        }
        let found = self.check(step.0)?;
        let name = finish_order::CHECKS
            .iter()
            .map(|(s, _)| s.0)
            .find(|s| *s == step.0)
            .unwrap_or("");
        self.found.push((name, found.clone()));
        Ok(found)
    }

    fn description(&mut self) -> Result<String, Stop> {
        Ok(self.drawing.rows.descriptions.join("\n"))
    }

    fn refuse(&mut self, text: String) -> Stop {
        Stop::Refused(text)
    }
}

impl Finishing<'_, '_> {
    /// The check `step`, `_Finishing`'s method of its name.
    fn check(&mut self, step: &str) -> Result<Vec<String>, Stop> {
        Ok(match step {
            "owned" => self.owned(),
            "cells" => self.cells()?,
            "ports_pinned" => self.ports_pinned(),
            "instances_placed" => self.instances_placed(),
            "fingers" => self.fingers(),
            "pins_on_metal" => self.pins_on_metal(),
            "off_grid" => self.off_grid()?,
            "unfound_names" => self.unfound_names(),
            "short_of_edges" => self.short_of_edges()?,
            "coincident_cuts" => self.coincident_cuts()?,
            "relax" => self.relax()?,
            other => self.checked(other)?,
        })
    }

    /// What the subcells that the cell places own (`_owned_by_subcells`),
    /// which later checks read.
    fn owned(&mut self) -> Vec<String> {
        let mut found = HashMap::new();
        for p in &self.placed {
            let Some(part) = p.part else { continue };
            for owned in part.devices.iter().chain(&part.instances) {
                found.insert(owned.clone(), p.name.clone());
            }
        }
        self.elsewhere = found;
        Vec::new()
    }

    /// The hierarchy's cells, each name's one (`Cell.cells`): two different
    /// cells of one name refused, in `finish`'s words.
    fn cells(&mut self) -> Result<Vec<String>, Stop> {
        let top = self.cell_name();
        let geometry = self.drawing.cell.clone();
        let placed: Vec<(&Tree, String)> = self
            .placed
            .iter()
            .map(|p| (p.tree, p.name.clone()))
            .collect();
        match cells::different(&top, &geometry, &placed) {
            Ok(None) => Ok(Vec::new()),
            Ok(Some(name)) => Err(Stop::Failed(Failure::Refused(format!(
                "{}: two different cells are named {name}",
                self.name
            )))),
            Err(words) => Err(Stop::Failed(raised(
                self.name.as_str(),
                "ValueError",
                words,
            ))),
        }
    }

    fn ports_pinned(&self) -> Vec<String> {
        let pinned: HashSet<&str> = self
            .drawing
            .cell
            .pins
            .iter()
            .map(|p| p.net.as_str())
            .collect();
        let missing: Vec<String> = self
            .ports()
            .into_iter()
            .filter(|p| !pinned.contains(p.as_str()))
            .collect();
        if missing.is_empty() {
            Vec::new()
        } else {
            vec![format!("port {} has no pin", missing.join(", "))]
        }
    }

    fn instances_placed(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let direct: BTreeSet<&str> = self
            .placed
            .iter()
            .filter(|p| !p.subcell())
            .map(|p| p.name.as_str())
            .collect();
        let twice: Vec<&str> = direct
            .iter()
            .copied()
            .filter(|n| self.elsewhere.contains_key(*n))
            .collect();
        if !twice.is_empty() {
            let owners: BTreeSet<&str> =
                twice.iter().map(|n| self.elsewhere[*n].as_str()).collect();
            problems.push(format!(
                "instance {} is placed both by the cell and by the subcell {}, whose part owns it",
                twice.join(", "),
                owners.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        let unowned: Vec<&str> = direct.iter().copied().filter(|n| !self.owns(n)).collect();
        if !unowned.is_empty() {
            problems.push(format!(
                "instance {} is placed, but the part of the subcell {} doesn't own it",
                unowned.join(", "),
                self.cell_name()
            ));
        }
        let unplaced: BTreeSet<&str> = instances(self.module)
            .iter()
            .map(|i| i.name.as_str())
            .filter(|n| self.owns(n) && !direct.contains(n) && !self.elsewhere.contains_key(*n))
            .collect();
        if !unplaced.is_empty() {
            problems.push(format!(
                "instance {} is not placed (in a row of cells, or Cell.place)",
                unplaced.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        problems
    }

    /// Each device of the module that the cell draws other than its count
    /// of: a MOSFET's fingers, a resistor's or a diode's as its rows drew
    /// them, a MIM capacitor's units by the top plates that it draws
    /// ([`Finishing::capacitor_units`]); and each that it draws and a
    /// subcell's own drawing's part doesn't own.
    fn fingers(&mut self) -> Vec<String> {
        let mut problems = Vec::new();
        let inputs: &Inputs = self.inputs;
        let rules = inputs.tech.pdk().layout.as_option().unwrap_or_else(|| {
            <pdk_rust_proto::ledare::LayoutRules as buffa::DefaultInstance>::default_instance()
        });
        let pools = units::Pools::of(self.module, rules);
        let drawn_of = &self.drawing.own.drawn;
        for device in devices(self.module) {
            let mut drawn = drawn_of.get(&device.name).copied().unwrap_or(0);
            if !self.owns(&device.name) {
                if drawn != 0 {
                    problems.push(format!(
                        "{} is drawn, but the part of the subcell {} doesn't own it",
                        device.name,
                        self.cell_name()
                    ));
                }
                continue;
            }
            // Counted by the top plates that the cell draws, below.
            if pools.holds(&device.name) {
                continue;
            }
            let expected = fingers_of(device);
            if self.elsewhere.contains_key(&device.name) {
                drawn += expected;
            }
            if drawn != expected {
                let what = if matches!(device.kind, Some(device::Kind::Mosfet(_))) {
                    "fingers"
                } else {
                    "devices"
                };
                problems.push(format!(
                    "{} has {expected} {what} in the schematic but {drawn} in the layout",
                    device.name
                ));
            }
        }
        let (found, drawn, plated) = self.capacitor_units(&pools);
        problems.extend(found);
        self.drawn_units = drawn;
        self.plated = plated;
        problems
    }

    /// What the cell draws of each pool of `pools`, the module's capacitors
    /// that a top plate can't tell apart: the top plates among its own
    /// shapes, and what each subcell that it places records in its cell
    /// (`Geometry.units`), which its own `finish` counted, each held to the
    /// subcell's part's count, by the subcell's name; the sum held to the
    /// cell's own count, the block's multipliers or a subcell's part's.
    /// A subcell's record is of a pool whole, its capacitors as the pool
    /// holds them, once, of a count more than none. The problems; each
    /// pool's sum where it is more than none, which a subcell's own drawing
    /// records; and each capacitor's units, its pool's sum dealt by the
    /// capacitors' counts in the plan, which the checks held the sum to.
    #[allow(clippy::type_complexity)]
    fn capacitor_units(
        &self,
        pools: &units::Pools<'_>,
    ) -> (Vec<String>, Vec<DrawnUnits>, Vec<(String, i64)>) {
        let mut problems = Vec::new();
        // The plates that the drawing's own rows turn a quarter, read in
        // their capacitors' frames, as the recognition reads them by the
        // turn that the cell records. A failure here is the `turned`
        // record's too, which raises it.
        let turned: BTreeSet<Rect> = (self.turned_devices().unwrap_or_default().iter())
            .filter(|t| t.rotation % 180 != 0)
            .flat_map(|t| t.plates.iter().map(|r| cell_tree::rect(Some(r))))
            .collect();
        let (own, joined) = pools.plates(&self.drawing.cell.shapes, &turned);
        problems.extend(joined);
        let mut total = own.clone();
        // Each pool's plates that each subcell records, by its name.
        let mut from: Vec<Vec<(&str, i64)>> = vec![Vec::new(); pools.devices.len()];
        let mut subcells: Vec<&Placed> = self.placed.iter().filter(|p| p.subcell()).collect();
        subcells.sort_by(|a, b| a.name.cmp(&b.name));
        for p in subcells {
            let Some(part) = p.part else { continue };
            let mut recorded = vec![0_i64; pools.devices.len()];
            let mut seen = vec![false; pools.devices.len()];
            for entry in &p.tree.geometry(0).units {
                let named = entry.devices.join(" and ");
                let pool = (entry.devices.first().and_then(|d| pools.pool(d))).filter(|&k| {
                    entry
                        .devices
                        .iter()
                        .map(String::as_str)
                        .eq(pools.devices[k].iter().copied())
                });
                let Some(k) = pool else {
                    problems.push(format!(
                        "the subcell {}'s cell records top plates of {named}, which aren't the \
                         module's MIM capacitors that a top plate can't tell apart, each such \
                         set whole",
                        p.name
                    ));
                    continue;
                };
                if entry.count <= 0 || seen[k] {
                    problems.push(format!(
                        "the subcell {}'s cell records {} {} of {named}{}: a subcell's cell \
                         records each set of capacitors that it draws plates of once, of a \
                         count more than none",
                        p.name,
                        entry.count,
                        units::plates_word(entry.count),
                        if seen[k] { " again" } else { "" }
                    ));
                    continue;
                }
                seen[k] = true;
                recorded[k] = entry.count;
            }
            for (k, devices) in pools.devices.iter().enumerate() {
                let planned: i64 = (devices.iter())
                    .map(|d| units::counted(part, d, pools.multiplier(d)))
                    .sum();
                if recorded[k] != planned {
                    problems.push(format!(
                        "the subcell {}'s cell records {} {} of {}, but its part counts {planned} \
                         {}: a placer credits a subcell with the units that its own `finish` \
                         counted, held to its plan",
                        p.name,
                        recorded[k],
                        units::plates_word(recorded[k]),
                        devices.join(" and "),
                        if planned == 1 { "unit" } else { "units" }
                    ));
                }
                if recorded[k] != 0 {
                    from[k].push((p.name.as_str(), recorded[k]));
                    total[k] = total[k].saturating_add(recorded[k]);
                }
            }
        }
        let mut drawn = Vec::new();
        let mut plated = Vec::new();
        for (k, devices) in pools.devices.iter().enumerate() {
            // A subcell's own drawing counts those that its part names, and
            // a pool of none of them is held to none: a plate of it is one
            // that its part doesn't own, refused here rather than by its
            // placer, a level late.
            let owned = devices.iter().any(|d| self.owns(d));
            let expected: i64 = (devices.iter())
                .map(|d| match self.part() {
                    None => pools.multiplier(d),
                    Some(part) => units::counted(part, d, pools.multiplier(d)),
                })
                .sum();
            if total[k] != expected {
                let who = devices.join(" and ");
                let in_part = devices.iter().any(|d| {
                    self.part()
                        .is_some_and(|p| p.units.iter().any(|u| u.device == *d))
                });
                problems.push(
                    if owned && from[k].is_empty() && !in_part && devices.len() == 1 {
                        format!(
                            "{who} has {expected} devices in the schematic but {} in the layout",
                            total[k]
                        )
                    } else {
                        let counted_in = if self.part().is_some() {
                            "the subcell's part"
                        } else {
                            "the schematic"
                        };
                        let mut of: Vec<String> = vec![format!("{} of its own shapes'", own[k])];
                        of.extend(
                            (from[k].iter())
                                .map(|(name, n)| format!("{n} of the subcell {name}'s")),
                        );
                        format!(
                            "{who} {} {expected} {} in {counted_in} but {} {} in the layout, {}",
                            if devices.len() == 1 { "has" } else { "have" },
                            if expected == 1 { "unit" } else { "units" },
                            total[k],
                            units::plates_word(total[k]),
                            of.join(", ")
                        )
                    },
                );
            }
            if total[k] > 0 {
                drawn.push(DrawnUnits {
                    devices: devices.iter().map(|d| (*d).to_string()).collect(),
                    count: total[k],
                    ..Default::default()
                });
            }
            // The pool's plates dealt to its capacitors: a pool of one all
            // of them, one of several by their counts in the plan, which
            // the checks above held the plates to.
            for d in devices.iter() {
                let units = match devices.len() {
                    1 => total[k],
                    _ => match self.part() {
                        None => pools.multiplier(d),
                        Some(part) => units::counted(part, d, pools.multiplier(d)),
                    },
                };
                if units > 0 {
                    plated.push(((*d).to_string(), units));
                }
            }
        }
        (problems, drawn, plated)
    }

    fn pins_on_metal(&self) -> Vec<String> {
        pins_off_metal(&self.drawing.cell)
    }

    /// The cell's shapes, pins and placements off the PDK's grid
    /// (`Layout._off_grid`).
    fn off_grid(&self) -> Result<Vec<String>, Stop> {
        let grid = self.inputs.tech.grid();
        if grid == 0 {
            return Err(Stop::Failed(raised(
                self.name.as_str(),
                "ZeroDivisionError",
                "integer modulo by zero",
            )));
        }
        let off = |values: &[i64]| values.iter().any(|v| v.rem_euclid(grid) != 0);
        let cell = &self.drawing.cell;
        let mut found: Vec<String> = Vec::new();
        for s in &cell.shapes {
            let r = cell_tree::rect(s.rect.as_option());
            if off(&[r.x0, r.y0, r.x1, r.y1]) {
                found.push(format!("{} {r} ({})", s.layer, s.net));
            }
        }
        for p in &cell.pins {
            let r = cell_tree::rect(p.rect.as_option());
            if off(&[r.x0, r.y0, r.x1, r.y1]) {
                found.push(format!("pin {} at {} {r}", p.net, p.layer));
            }
        }
        for p in &cell.placements {
            if off(&[p.x, p.y]) {
                found.push(format!("{} at ({}, {}) um", p.name, um(p.x), um(p.y)));
            }
        }
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let more = if found.len() > 4 {
            format!("; and {} more", found.len() - 4)
        } else {
            String::new()
        };
        Ok(vec![format!(
            "off the {grid} nm grid: {}{more}",
            found[..found.len().min(4)].join("; ")
        )])
    }

    /// The statements that name a routing object that no lowering held
    /// (`Layout._unfound_names`).
    fn unfound_names(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let orders: Vec<&Stated> = self
            .drawing
            .orders
            .records()
            .iter()
            .filter_map(|r| match &r.object {
                Object::Stated(s) => Some(s),
                _ => None,
            })
            .collect();
        let vias = &self.drawing.own.vias_found;
        let lowerings = self.drawing.own.lowerings;
        let missing_words = |missing: &[&String]| -> (String, &'static str) {
            let names: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
            (
                names.join(" and "),
                if missing.len() == 1 { "is" } else { "are" },
            )
        };
        for s in self.stated() {
            if let Stated::Ordered(_) = s
                && !orders.contains(&s)
            {
                problems.push(format!(
                    "{s}: no routing lowering of the layout held both objects that it names \
                     when it was stated: name them as the routing names them, and state it \
                     before the lowering that draws them"
                ));
            }
        }
        // The rows' heads that the statements name by their pins, which the
        // rows drew with one cut, whatever the routing, each with its net.
        let heads: HashMap<String, String> = (self.drawing.rows.native.as_ref())
            .and_then(|native| native.placed())
            .and_then(Result::ok)
            .map(|placed| {
                (placed.head_cuts.iter())
                    .map(|c| {
                        let net = c.cut.as_option().map(|cut| cut.net.clone());
                        (c.via.clone(), net.unwrap_or_default())
                    })
                    .collect()
            })
            .unwrap_or_default();
        for s in self.stated() {
            let Stated::SingleCuts(statement) = s else {
                continue;
            };
            // A head of another net than the statement's, as the lowering
            // refuses such a via.
            for (head, net) in statement.at.iter().filter_map(|v| heads.get_key_value(v)) {
                if !statement.nets.contains(net) {
                    problems.push(format!(
                        "{s}: {head} is a head of {net}, not of the statement's nets"
                    ));
                }
            }
            if statement.at.iter().all(|v| heads.contains_key(v)) {
                continue;
            }
            if lowerings == 0 {
                problems.push(format!(
                    "{s} names vias, but the layout lowers no routing, whose vias at names: a \
                     layout drawn directly states its nets' single cuts whole"
                ));
                continue;
            }
            let missing: Vec<&String> = (statement.at.iter())
                .filter(|v| !vias.contains(*v) && !heads.contains_key(*v))
                .collect();
            if !missing.is_empty() {
                let (names, verb) = missing_words(&missing);
                problems.push(format!(
                    "{s}: {names} {verb} no routing object of the layout: name the vias as its \
                     routing names them, and again after an edit renames them"
                ));
            }
        }
        for s in self.stated() {
            let Stated::TwoCuts(two) = s else { continue };
            let missing: Vec<&String> = two.at.iter().filter(|v| !vias.contains(*v)).collect();
            if !missing.is_empty() {
                let (names, verb) = missing_words(&missing);
                problems.push(format!(
                    "{s}: {names} {verb} no via of the layout's routing: name the vias as its \
                     routing names them, and again after an edit renames them"
                ));
            }
        }
        for s in self.stated() {
            let Stated::Relaxation(pads) = s else {
                continue;
            };
            if pads.kind != statements::Relaxed::NoEndPads {
                continue;
            }
            let missing: Vec<&String> = pads.at.iter().filter(|v| !vias.contains(*v)).collect();
            if !missing.is_empty() {
                let (names, verb) = missing_words(&missing);
                problems.push(format!(
                    "{s}: {names} {verb} no via of the layout's routing: name the vias as its \
                     routing names them, and again after an edit renames them"
                ));
            }
        }
        for s in self.stated() {
            let Stated::Sided(side) = s else { continue };
            if !vias.contains(&side.via) {
                problems.push(format!(
                    "{s}: {} is no via of the layout's routing: name the via as its routing \
                     names it, and again after an edit renames it",
                    side.via
                ));
            }
        }
        problems
    }

    /// The wires that routing ended at the cell's edge but that no longer
    /// reach it (`Layout._short_of_edges`).
    fn short_of_edges(&self) -> Result<Vec<String>, Stop> {
        let mut problems = Vec::new();
        if self.drawing.own.to_edges.is_empty() {
            return Ok(problems);
        }
        let bbox = self.bbox()?;
        for object in &self.drawing.own.to_edges {
            let Object::Lowered(bytes) = object else {
                continue;
            };
            let edge = build_decode::decode::<lowering_rust_proto::ledare::lowering::ToEdge>(bytes)
                .map_err(|error| Failure::Unread(format!("a wire to an edge: {error}")))?;
            let Some(shape) = edge.shape.as_option() else {
                continue;
            };
            let r = cell_tree::rect(shape.rect.as_option());
            // The side as the lowering's messages read it, which refuse an
            // edge of none of the four before.
            let Some(side) = edge.side.as_known() else {
                continue;
            };
            let (side, axis, reached, at) = match side {
                port::Edge::TOP => ("top", "y", r.y1, bbox.y1),
                port::Edge::BOTTOM => ("bottom", "y", r.y0, bbox.y0),
                port::Edge::LEFT => ("left", "x", r.x0, bbox.x0),
                port::Edge::RIGHT => ("right", "x", r.x1, bbox.x1),
                _ => continue,
            };
            if reached != at {
                problems.push(format!(
                    "{} ({}, {}) was routed to the cell's {side} edge, at {axis} = {} um, but \
                     the cell now ends at {axis} = {} um: draw what extends it before the \
                     routing",
                    edge.segment,
                    shape.layer,
                    shape.net,
                    um(reached),
                    um(at)
                ));
            }
        }
        Ok(problems)
    }

    /// Each cut that two drawings draw at one place on one layer
    /// (`Layout._coincident_cuts`), which refuses the cell.
    fn coincident_cuts(&self) -> Result<Vec<String>, Stop> {
        let tech = &self.inputs.tech;
        let mut drawings: Vec<(String, Vec<(String, Rect)>)> = vec![(
            "the cell's own".to_string(),
            self.drawing
                .cell
                .shapes
                .iter()
                .map(|s| (s.layer.clone(), cell_tree::rect(s.rect.as_option())))
                .collect(),
        )];
        let mut subcells: Vec<&Placed> = self.placed.iter().filter(|p| p.subcell()).collect();
        subcells.sort_by(|a, b| a.name.cmp(&b.name));
        for p in subcells {
            let made = &p.tree.cells()[0];
            let geometry = p.tree.geometry(0);
            let mut shapes = Vec::new();
            for (s, rect) in geometry.shapes.iter().zip(&made.rects) {
                let moved = p
                    .transform
                    .checked_rect(rect)
                    .ok_or_else(|| self.overflow())?;
                shapes.push((s.layer.clone(), moved));
            }
            drawings.push((format!("the subcell {}'s", p.name), shapes));
        }
        let mut owners: HashMap<(String, Rect), String> = HashMap::new();
        let mut found: Vec<((String, Rect), Vec<String>)> = Vec::new();
        for (who, shapes) in &drawings {
            for (layer, rect) in shapes {
                if !tech.is_cut(layer) {
                    continue;
                }
                let key = (layer.clone(), *rect);
                let first = owners
                    .entry(key.clone())
                    .or_insert_with(|| who.clone())
                    .clone();
                if first != *who {
                    match found.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, whos)) => {
                            if !whos.contains(who) {
                                whos.push(who.clone());
                            }
                        }
                        None => found.push((key, vec![first, who.clone()])),
                    }
                }
            }
        }
        let coincident: Vec<String> = found
            .iter()
            .map(|((layer, rect), whos)| {
                format!(
                    "{} {layer} cuts coincide at {rect}, one cut that each drawing would claim: \
                     draw it in one of them, where the other lands its metal on it",
                    whos.join(" and ")
                )
            })
            .collect();
        if coincident.is_empty() {
            Ok(Vec::new())
        } else {
            Err(Stop::Failed(Failure::Refused(format!(
                "{}: {}",
                self.name,
                coincident.join("; ")
            ))))
        }
    }

    /// A cell placed past the 64 bits of a coordinate, as the Python's
    /// `Shape.transformed` raised it.
    pub fn overflow(&self) -> Stop {
        overflow_in(&self.name)
    }

    /// The cell's box (`Cell.bbox`): its shapes, its pins and the cells
    /// that it places, where they stand.
    pub fn bbox(&self) -> Result<Rect, Stop> {
        let cell = &self.drawing.cell;
        let mut boxes: Vec<Rect> = cell
            .shapes
            .iter()
            .map(|s| cell_tree::rect(s.rect.as_option()))
            .chain(
                cell.pins
                    .iter()
                    .map(|p| cell_tree::rect(p.rect.as_option())),
            )
            .collect();
        for p in &self.placed {
            if let Some(b) = cells::bounds(p.tree, 0).map_err(|_| self.overflow())? {
                boxes.push(
                    p.transform
                        .checked_rect(&b)
                        .ok_or_else(|| self.overflow())?,
                );
            }
        }
        Rect::bounding(boxes).ok_or_else(|| {
            Stop::Failed(raised(
                self.name.as_str(),
                "ValueError",
                "an empty cell has no box",
            ))
        })
    }
}

/// A cell placed past the 64 bits of a coordinate in the layout `name`, as
/// the Python's `Shape.transformed` raised it.
pub(crate) fn overflow_in(name: &str) -> Stop {
    Stop::Failed(raised(
        name,
        "OverflowError",
        cell_tree::Overflow.to_string(),
    ))
}

/// How many fingers of `device` a layout draws (`_fingers`); for a resistor
/// or capacitor, its multiplier; one of any other.
pub fn fingers_of(device: &Device) -> i64 {
    match &device.kind {
        Some(device::Kind::Mosfet(m)) => i64::from(m.fingers) * i64::from(m.multiplier),
        Some(device::Kind::PdkResistor(r)) => i64::from(r.multiplier),
        Some(device::Kind::PdkCapacitor(c)) => i64::from(c.multiplier),
        Some(
            device::Kind::PdkDiode(_)
            | device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::VoltageSource(_)
            | device::Kind::CurrentSource(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        )
        | None => 1,
    }
}

/// `nm` in um, as Python's `f"{nm / 1000:g}"` writes it.
pub fn um(nm: i64) -> String {
    python_format::format_g(python_format::true_divide(nm, 1000))
}

/// The drawn cell's message, of `name`, as its `Cell` would write it.
pub fn cell_message(name: &str, geometry: &Geometry) -> cell_rust_proto::ledare::Cell {
    cell_rust_proto::ledare::Cell {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(geometry.clone()))),
        ..Default::default()
    }
}

/// How many pins must read a group of shapes for its index to pay: a group
/// that fewer read is scanned whole by each, as an index of a few vast
/// shapes fills many squares for one lookup (commit 2805c7bff: eight shapes
/// 500 µm square and one pin, 333 ms indexed, 1.8 µs scanned in Python).
const INDEXED: usize = 8;

/// Each of `cell`'s pins that isn't on its net's metal among its shapes,
/// in `finish`'s words (`Layout.finish`'s `pins_on_metal`, layout.py's
/// `_pins_off_metal`): its shapes grouped by layer and net once, each group
/// in the cell's order, and each pin's rectangle covered by those of its
/// group that overlap it, in that order. A group that `INDEXED` pins or
/// more read is indexed once (`relaxed_room::Near`, which the old
/// `_core.RelaxedNear` gave the Python), by its rectangles alone, so that a pin reads the
/// shapes near it, not its whole group, which was quadratic in a group of
/// many pins: its candidates in the order of adding, the cell's, those that
/// overlap it kept. A group that fewer read, and a pin whose rectangle is
/// inverted, which no square of the index holds, read the group whole.
pub fn pins_off_metal(cell: &Geometry) -> Vec<String> {
    pins_off_metal_counted(cell).0
}

/// [`pins_off_metal`], also returning how many `(layer, net)` groups built a
/// `relaxed_room::Near` index, for tests that hold the `INDEXED` threshold.
fn pins_off_metal_counted(cell: &Geometry) -> (Vec<String>, usize) {
    let mut metal: HashMap<(&str, &str), Vec<Rect>> = HashMap::new();
    for s in &cell.shapes {
        metal
            .entry((s.layer.as_str(), s.net.as_str()))
            .or_default()
            .push(cell_tree::rect(s.rect.as_option()));
    }
    let mut readers: HashMap<(&str, &str), usize> = HashMap::new();
    for pin in &cell.pins {
        *readers
            .entry((pin.layer.as_str(), pin.net.as_str()))
            .or_default() += 1;
    }
    let mut indexed: HashMap<(&str, &str), ::relaxed_room::Near> = HashMap::new();
    let mut indexes_built: usize = 0;
    let mut problems = Vec::new();
    for pin in &cell.pins {
        let rect = cell_tree::rect(pin.rect.as_option());
        let key = (pin.layer.as_str(), pin.net.as_str());
        let inverted = rect.x0 > rect.x1 || rect.y0 > rect.y1;
        let over: Vec<Rect> = match metal.get(&key) {
            None => Vec::new(),
            Some(rects) if inverted || readers[&key] < INDEXED => rects
                .iter()
                .copied()
                .filter(|r| r.overlaps(&rect))
                .collect(),
            Some(rects) => {
                let near = indexed.entry(key).or_insert_with(|| {
                    indexes_built += 1;
                    let mut near = ::relaxed_room::Near::new();
                    for r in rects {
                        near.add(::relaxed_room::Kept {
                            layer: String::new(),
                            rect: *r,
                            net: String::new(),
                            relaxed_strip: false,
                        });
                    }
                    near
                });
                near.indices(&[""], &rect, 0)
                    .into_iter()
                    .map(|i| rects[i])
                    .filter(|r| r.overlaps(&rect))
                    .collect()
            }
        };
        let covered = geometry::covered::<()>(&rect, over.into_iter().map(Ok)).unwrap_or(false);
        if !covered {
            problems.push(format!(
                "pin {} at {} {rect} is not on a shape of its net",
                pin.net, pin.layer
            ));
        }
    }
    (problems, indexes_built)
}

/// Runs `record_names` on an unfinished drawing without running `finish`'s
/// checks (`row_records`, `gaps_alike_record`).
fn record_steps(
    drawing: &mut Drawing,
    inputs: &Inputs,
    record_names: &[&str],
) -> Result<(), Failure> {
    let module = top(inputs)?.clone();
    let name = module.name.clone();
    let mut steps = Finishing {
        drawing,
        inputs,
        module: &module,
        name,
        placed: Vec::new(),
        found: Vec::new(),
        at: "",
        elsewhere: HashMap::new(),
        areas: Vec::new(),
        junctions: None,
        stacks: Vec::new(),
        well_nets: Vec::new(),
        cells: Vec::new(),
        pad_passes: None,
        clearance_checks: 0,
        drawn_units: Vec::new(),
        plated: Vec::new(),
        checked_abutment: None,
        relaxed_origins: HashMap::new(),
    };
    for step in record_names {
        steps.record(step).map_err(|stop| match stop {
            Stop::Failed(failure) => failure,
            Stop::RaisedAs(_, words) | Stop::Refused(words) => Failure::Refused(words),
        })?;
    }
    Ok(())
}

/// Populates `drawing.cell`'s row records (`guard_rings`, `tap_rows` and
/// `transistor_rows`) on an unfinished drawing without running `finish`'s
/// checks: for the placed-rows fixtures' test-only binary (`finish_placed`).
/// The drawing program writes these records within `finish`.
pub fn row_records(drawing: &mut Drawing, inputs: &Inputs) -> Result<(), Failure> {
    record_steps(
        drawing,
        inputs,
        &["guard_rings", "tap_rows", "transistor_rows"],
    )
}

/// Populates `drawing.cell`'s `gaps_alike` record on an unfinished drawing
/// without running `finish`'s checks: for lowering tests that check the
/// gaps-alike record before a full block's connectivity finishes.
pub fn gaps_alike_record(drawing: &mut Drawing, inputs: &Inputs) -> Result<(), Failure> {
    record_steps(drawing, inputs, &["gaps_alike"])
}

/// The gates that G13 adds no metal over (`Finishing::kept_off_gates`), read
/// directly on an unfinished drawing without running `finish`'s checks or
/// requiring a PDK with `relaxed_line_width_percent` set: for tests that hold
/// the keep-off list directly (matching `Layout._kept_off_gates`).
pub fn kept_off_gates(drawing: &mut Drawing, inputs: &mut Inputs) -> Result<Vec<KeepOff>, Failure> {
    with_finishing(drawing, inputs, None, |steps| {
        steps.kept_off_gates().map_err(|stop| match stop {
            Stop::Failed(failure) => failure,
            Stop::RaisedAs(_, words) | Stop::Refused(words) => Failure::Refused(words),
        })
    })
}

/// Production `fill_exclusion::over_reserved` over the unfinished drawing
/// assembled with its subcells (`Finishing::over_reserved`), matching
/// fill_exclusion.py's `over_reserved` of `layout._assembled()`: for lowering
/// tests that check reserved metal before a full block's connectivity finishes.
pub fn over_reserved(drawing: &mut Drawing, inputs: &mut Inputs) -> Result<Vec<String>, Failure> {
    with_finishing(drawing, inputs, None, |steps| {
        steps.over_reserved().map_err(|stop| match stop {
            Stop::Failed(failure) => failure,
            Stop::RaisedAs(_, words) | Stop::Refused(words) => Failure::Refused(words),
        })
    })
}
