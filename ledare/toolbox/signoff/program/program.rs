// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off checks' program in Rust (proposals/done/layout_in_rust.md, step
//! 15g6), which writes a layout's sign-off report as main.py, the Python
//! program that step 15g6b deleted, wrote it, with
//! no Python: of its cells' message, its circuit, its PDK's descriptor and
//! the sign-off tool's configuration, its fourteen hazards filled from the
//! PDK package's estimates with the fills' records (ledare/pdk/
//! signoff_tool.proto; proposals/done/pdk_packages.md, "Step 2's toolbox
//! split", 2.17), (`measure`); and of the circuit alone, for a sweep that draws
//! no layout (`measure_circuit`). Each check runs on its crate in main.py's
//! order, an error that main.py caught in the report's `errors`, in its
//! words, and one that it let through the program's error, by the class and
//! the words that Python raised (`Raised`).

use std::collections::HashMap;

use buffa::Message;
use cell_tree::{Refusal, Tree};
use circuit_rust_proto::ledare::{Device, Package, module};
use declarations_rust_proto::ledare::procedural::{Declarations, part as decl_part};
use fill_mirrored_rust_proto::ledare::fill::FillMirrored;
use fill_removed_rust_proto::ledare::fill::{FillRemoved, PathStep};
use model_bins_rust_proto::ledare::ModelBins;
use pdk_rust_proto::ledare::Pdk;
use report_rust_proto::ledare::{
    MirroredFill, MirroredFillLayer, RemovedFill, RemovedLayer, SignoffError, SignoffReport,
    TestedChild, UncheckedHazard,
};
use signoff_cells::{Cells, Failure, python};
use signoff_tool_rust_proto::ledare::SignoffToolConfig;
use tech::Tech;

pub mod files;

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;

/// An error that the program raises, as the Python raised it: its class,
/// by the name that Python's traceback gives it, and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub class: String,
    pub words: String,
}

impl Raised {
    pub fn new(class: &str, words: impl Into<String>) -> Raised {
        Raised {
            class: class.to_owned(),
            words: words.into(),
        }
    }
}

impl From<(&'static str, String)> for Raised {
    fn from((class, words): (&'static str, String)) -> Raised {
        Raised::new(class, words)
    }
}

impl From<Failure> for Raised {
    fn from(failure: Failure) -> Raised {
        failure.python().into()
    }
}

/// protobuf's error of bytes that aren't a message of `kind`.
fn decode_error(kind: &str) -> Raised {
    Raised::new(
        "google.protobuf.message.DecodeError",
        format!("Error parsing message with type '{kind}'"),
    )
}

/// `bytes` decoded as `M`, a message of `kind`, as protobuf's `FromString`
/// reads it, as many elements as a layout has.
fn decoded<M: Message>(bytes: &[u8], kind: &str) -> Result<M, Raised> {
    build_decode::decode(bytes).map_err(|_| decode_error(kind))
}

/// A step of a placement's way down from the top cell, as the report names
/// it (`RemovedFill.path`): its instance's name, a member of an array's
/// with its column and row in brackets.
fn step_name(step: &PathStep) -> String {
    match step.member.as_option() {
        Some(member) => format!("{}[{},{}]", step.name, member.column, member.row),
        None => step.name.clone(),
    }
}

/// `report` with each placement of `removed`, a layout's fill's record of
/// what it left out of its blocks' fill (ledare/layout/fill/
/// fill_removed.proto), that gave some up, in its order
/// (`SignoffReport.removed_fill`); a record that doesn't decode is refused,
/// as `FillRemoved.FromString` raises.
pub fn with_removed_fill(report: &mut SignoffReport, removed: &[u8]) -> Result<(), Raised> {
    let found: FillRemoved = decoded(removed, "ledare.fill.FillRemoved")?;
    for placement in &found.placements {
        if placement.removed.is_empty() {
            continue;
        }
        report.removed_fill.push(RemovedFill {
            path: placement
                .path
                .iter()
                .map(step_name)
                .collect::<Vec<String>>()
                .join("/"),
            cell: placement.cell.clone(),
            layers: placement
                .removed
                .iter()
                .map(|r| RemovedLayer {
                    layer: r.layer.clone(),
                    polygons: r.polygons,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
    }
    Ok(())
}

/// `report` with the layout's mirrored-top-to-bottom fill counts from
/// `mirrored` (ledare/layout/fill/fill_mirrored.proto), and the frames whose
/// strips are so mirrored, where `across_middle` is true
/// (`SignoffReport.mirrored_fill`); leaves `report.mirrored_fill`
/// empty where `across_middle` is false; refuses bytes that don't decode as
/// `FillMirrored`.
pub fn with_mirrored_fill(report: &mut SignoffReport, mirrored: &[u8]) -> Result<(), Raised> {
    let found: FillMirrored = decoded(mirrored, "ledare.fill.FillMirrored")?;
    if !found.across_middle {
        return Ok(());
    }
    report.mirrored_fill.push(MirroredFill {
        layers: found
            .layers
            .iter()
            .map(|l| MirroredFillLayer {
                layer: l.layer.clone(),
                across_middle: l.across_middle,
                across_axis: l.across_axis,
                ..Default::default()
            })
            .collect(),
        comparison_error: found.comparison_error,
        frames: found.frames,
        ..Default::default()
    });
    Ok(())
}

/// The error of a library that the tree refused, as `Library.FromString`
/// or `from_library` raised it.
fn refused(refusal: Refusal) -> Raised {
    let class = match refusal.kind() {
        "CellError" => "ledare.layout.cell.CellError",
        "DecodeError" => "google.protobuf.message.DecodeError",
        other => other,
    };
    Raised::new(class, refusal.to_string())
}

/// The files that the program reads, each read when Python's `main` read
/// it: the cells' message, the circuit, the PDK's descriptor, the sign-off
/// tool's configuration, and its MOSFET cells' models' bins, read where the
/// device sizes ask for them, by the name of the PDK that the descriptor
/// names, as main.py's `model_bins.load(pdk.name)` found them.
pub struct Files<'a> {
    pub cells: &'a dyn Fn() -> Result<Vec<u8>, Raised>,
    pub circuit: &'a dyn Fn() -> Result<Vec<u8>, Raised>,
    pub descriptor: &'a dyn Fn() -> Result<Vec<u8>, Raised>,
    pub config: &'a dyn Fn() -> Result<Vec<u8>, Raised>,
    pub bins: &'a dyn Fn(&str) -> Result<Vec<u8>, Raised>,
}

/// The fourteen hazards that the program checks, by their fields' names, in
/// the catalogue's order, as the configuration declares them
/// (`SignoffToolConfig`), by which the report records the estimates that the
/// checks held, as main.py sorted them by the catalogue's fields' index
/// (`record_estimated`).
pub const HAZARDS: [&str; 14] = [
    "tap_distance",
    "well_bias",
    "tap_contacts",
    "contact_coverage",
    "redundant_cuts",
    "matched_cuts",
    "device_sizes",
    "mos_capacitor_area",
    "speed_critical_fanout",
    "butted_taps",
    "guard_rings",
    "routing_over_resistors",
    "u_shaped_diffusion",
    "source_tap_distance",
];

/// Whether `config` answers `hazard`, one of `HAZARDS`, by its figures
/// (`limits`), so that Ledare's check of it runs: by what the check reads
/// (main.py's `_runs`); no other name.
fn by_limits(config: &SignoffToolConfig, hazard: &str) -> bool {
    use pdk_rust_proto::ledare as descriptor;
    use signoff_rust_proto::ledare as catalogue;
    match hazard {
        "tap_distance" => matches!(
            config.tap_distance.answer,
            Some(descriptor::tap_distance::Answer::Limits(_))
        ),
        "well_bias" => matches!(
            config.well_bias.answer,
            Some(catalogue::well_bias::Answer::Limits(_))
        ),
        "tap_contacts" => matches!(
            config.tap_contacts.answer,
            Some(catalogue::tap_contacts::Answer::Limits(_))
        ),
        "contact_coverage" => matches!(
            config.contact_coverage.answer,
            Some(catalogue::contact_coverage::Answer::Limits(_))
        ),
        "redundant_cuts" => matches!(
            config.redundant_cuts.answer,
            Some(catalogue::redundant_cuts::Answer::Limits(_))
        ),
        "matched_cuts" => matches!(
            config.matched_cuts.answer,
            Some(descriptor::matched_cuts::Answer::Limits(_))
        ),
        "device_sizes" => matches!(
            config.device_sizes.answer,
            Some(catalogue::device_sizes::Answer::Limits(_))
        ),
        "mos_capacitor_area" => matches!(
            config.mos_capacitor_area.answer,
            Some(catalogue::mos_capacitor_area::Answer::Limits(_))
        ),
        "speed_critical_fanout" => matches!(
            config.speed_critical_fanout.answer,
            Some(catalogue::speed_critical_fanout::Answer::Limits(_))
        ),
        "butted_taps" => matches!(
            config.butted_taps.answer,
            Some(catalogue::butted_taps::Answer::Limits(_))
        ),
        "guard_rings" => matches!(
            config.guard_rings.answer,
            Some(catalogue::guard_rings::Answer::Limits(_))
        ),
        "routing_over_resistors" => matches!(
            config.routing_over_resistors.answer,
            Some(catalogue::routing_over_resistors::Answer::Limits(_))
        ),
        "u_shaped_diffusion" => matches!(
            config.u_shaped_diffusion.answer,
            Some(catalogue::u_shaped_diffusion::Answer::Limits(_))
        ),
        "source_tap_distance" => matches!(
            config.source_tap_distance.answer,
            Some(catalogue::source_tap_distance::Answer::Limits(_))
        ),
        _ => false,
    }
}

/// The sign-off tool's configuration, filled from the PDK package's
/// estimates, as the tool's `config` keeps it (answers.py): the fourteen
/// hazards' answers, the matched cuts' guidelines, the catalogue's unchecked
/// hazards, and the fills, in their order.
struct Configured {
    config: SignoffToolConfig,
}

impl Configured {
    fn read(bytes: &[u8]) -> Result<Configured, Raised> {
        Ok(Configured {
            config: decoded(bytes, "ledare.SignoffToolConfig")?,
        })
    }

    /// Whether the answer of `hazard` has Ledare's check run: by what the
    /// check reads (main.py's `_runs`).
    fn runs(&self, hazard: &str) -> bool {
        by_limits(&self.config, hazard)
    }

    /// Whether an estimate filled a figure of `hazard`'s answer
    /// (`Filled.of`).
    fn filled(&self, hazard: &str) -> bool {
        self.config.fills.iter().any(|f| f.hazard == hazard)
    }

    /// Whether an estimate filled `field` of `hazard`'s answer: the field
    /// itself, or the whole answer, as an estimate of no field fills it.
    fn filled_field(&self, hazard: &str, field: &str) -> bool {
        self.config
            .fills
            .iter()
            .any(|f| f.hazard == hazard && (f.field.is_empty() || f.field == field))
    }
}

/// A report being written, with what each check held.
struct Writing<'f> {
    found: SignoffReport,
    held: HashMap<&'static str, usize>,
    filled: &'f Configured,
}

impl Writing<'_> {
    /// Records that the check of `hazard` ran without error, where its
    /// answer has it run (main.py's `_checked`).
    fn checked(&mut self, hazard: &str) {
        if self.filled.runs(hazard) {
            self.found.checked.push(hazard.to_owned());
        }
    }

    fn error(&mut self, hazard: &str, reason: String) {
        self.found.errors.push(SignoffError {
            hazard: hazard.to_owned(),
            reason,
            ..Default::default()
        });
    }

    /// `bytes`, a `SignoffReport`'s, merged into the report, as protobuf's
    /// `MergeFromString` merges them.
    fn merge(&mut self, bytes: &[u8]) -> Result<(), Raised> {
        let mut whole = self.found.encode_to_vec();
        whole.extend_from_slice(bytes);
        self.found = decoded(&whole, "ledare.SignoffReport")?;
        Ok(())
    }
}

/// The report's beginning, as the crate `signoff_report` began it of the
/// catalogue: the hazards that the catalogue answers as unchecked, in its
/// order, which the configuration lists (`SignoffToolConfig.unchecked`).
fn begun<'f>(cell: &str, pdk: &str, filled: &'f Configured) -> Writing<'f> {
    Writing {
        found: SignoffReport {
            cell: cell.to_owned(),
            pdk: pdk.to_owned(),
            unchecked: filled
                .config
                .unchecked
                .iter()
                .map(|u| UncheckedHazard {
                    hazard: u.hazard.clone(),
                    reason: u.reason.clone(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
        held: HashMap::new(),
        filled,
    }
}

/// One declared child field's tested layout cells (`--tested=<field>|<target>|<cells_binpb>`).
#[derive(Clone, Debug, Default)]
pub struct TestedChildInput {
    pub field: String,
    pub target: String,
    pub cells: Vec<u8>,
}

/// Optional declared-child metadata passed to `report` so direct placements
/// whose cells and circuit instances match their own declared field's tested
/// layout can be recorded on `SignoffReport.tested_children` and attached onto
/// finding/stated parts.
#[derive(Clone, Debug, Default)]
pub struct ChildInputs {
    /// Serialized `ledare.procedural.Declarations` bytes (`--declarations`).
    pub declarations: Option<Vec<u8>>,
    /// Each field's own tested layout cells and target label (`--tested`).
    pub tested: Vec<TestedChildInput>,
}

/// Resolves verified direct (level-1) tested children of `tree` and `package`
/// on `pdk_name` (Proposal Rules 1 & 2): maps each unique direct layout
/// instance in `tree.cells()[0]` to its exact declared field via
/// `--declarations`, looks up that field's exact target and tested library in
/// `--tested`, verifies that both the placed cell's name and fingerprint match
/// that field's tested top cell, and verifies that `package`'s top module has a
/// matching unique direct circuit instance whose module equals that tested top
/// cell name.
pub fn resolve_tested_children(
    tree: &Tree,
    package: &Package,
    pdk_name: &str,
    inputs: &ChildInputs,
) -> Result<Vec<TestedChild>, Raised> {
    if inputs.declarations.is_none() && inputs.tested.is_empty() {
        return Ok(Vec::new());
    }
    let mut seen_fields: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for entry in &inputs.tested {
        if !seen_fields.insert(entry.field.as_str()) {
            return Err(Raised::new(
                "ValueError",
                format!("--tested gives field {:?} twice", entry.field),
            ));
        }
    }
    let Some(decl_bytes) = &inputs.declarations else {
        return Ok(Vec::new());
    };
    let declarations: Declarations = decoded(decl_bytes, "ledare.procedural.Declarations")?;
    let mut field_by_instance: HashMap<&str, Option<&str>> = HashMap::new();
    for part in &declarations.parts {
        if let Some(decl_part::Part::Instance(inst)) = &part.part
            && !part.name.is_empty()
            && !inst.child.is_empty()
        {
            field_by_instance
                .entry(part.name.as_str())
                .and_modify(|slot| *slot = None)
                .or_insert(Some(inst.child.as_str()));
        }
    }
    // Validate every `--tested` library's PDK and decode cleanly even if a
    // field has no placed instance, matching matching_report's PDK check.
    let mut expected_by_field: HashMap<&str, (&str, String, String)> = HashMap::new();
    for entry in &inputs.tested {
        let library = Tree::decoded(&entry.cells).map_err(refused)?;
        if library.pdk != pdk_name {
            return Err(Raised::new(
                "ValueError",
                format!(
                    "--tested for field {} has the cells of {} on {}, not on {pdk_name}",
                    entry.field, library.top, library.pdk
                ),
            ));
        }
        let tested_top = library.top.clone();
        let child_tree = Tree::of(library, entry.cells.clone()).map_err(refused)?;
        let prints = cell_fingerprint::fingerprints(&child_tree)
            .map_err(|e| Raised::new("ValueError", e.to_string()))?;
        if let Some(top_print) = prints.into_iter().next()
            && expected_by_field
                .insert(
                    entry.field.as_str(),
                    (entry.target.as_str(), tested_top, top_print),
                )
                .is_some()
        {
            return Err(Raised::new(
                "ValueError",
                format!("--tested gives field {:?} twice", entry.field),
            ));
        }
    }
    let top_instances = &tree.cells()[0].instances;
    if top_instances.is_empty() || expected_by_field.is_empty() {
        return Ok(Vec::new());
    }
    // Index unique direct circuit instances in `package`'s top module so layout
    // certification also proves the circuit instance instantiates the tested
    // child's module.
    let mut circuit_module_by_instance: HashMap<&str, Option<&str>> = HashMap::new();
    if let Some(top_module) = package.modules.iter().find(|m| m.name == package.top)
        && let Some(module::Body::Netlist(netlist)) = &top_module.body
    {
        for inst in &netlist.instances {
            if !inst.name.is_empty() {
                circuit_module_by_instance
                    .entry(inst.name.as_str())
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(inst.module.as_str()));
            }
        }
    }
    // Count direct instance name occurrences so any ambiguous duplicate name is
    // left unverified rather than attributed arbitrarily.
    let mut name_counts: HashMap<&str, usize> = HashMap::new();
    for inst in top_instances {
        if !inst.name.is_empty() {
            *name_counts.entry(inst.name.as_str()).or_insert(0) += 1;
        }
    }
    let parent_prints = cell_fingerprint::fingerprints(tree)
        .map_err(|e| Raised::new("ValueError", e.to_string()))?;
    let mut verified: Vec<TestedChild> = Vec::new();
    for inst in top_instances {
        if inst.name.is_empty() || name_counts.get(inst.name.as_str()).copied() != Some(1) {
            continue;
        }
        let Some(Some(field)) = field_by_instance.get(inst.name.as_str()).copied() else {
            continue;
        };
        let Some(&(target, ref tested_top, ref expected_print)) = expected_by_field.get(field)
        else {
            continue;
        };
        if tree.name(inst.cell) != tested_top.as_str() {
            continue;
        }
        if parent_prints.get(inst.cell).map(String::as_str) != Some(expected_print.as_str()) {
            continue;
        }
        if circuit_module_by_instance.get(inst.name.as_str()).copied()
            != Some(Some(tested_top.as_str()))
        {
            continue;
        }
        verified.push(TestedChild {
            instance: inst.name.clone(),
            field: field.to_owned(),
            target: target.to_owned(),
            ..Default::default()
        });
    }
    verified.sort_by(|a, b| a.instance.cmp(&b.instance));
    Ok(verified)
}

/// Populates `report.tested_children` and attaches `(field, child)` onto every
/// finding part, stated single-cut part, and stated matched-cut record whose
/// direct `instance` is verified.
fn attach_tested_children(report: &mut SignoffReport, tested_children: Vec<TestedChild>) {
    if tested_children.is_empty() {
        return;
    }
    let by_instance: HashMap<&str, (&str, &str)> = tested_children
        .iter()
        .map(|tc| {
            (
                tc.instance.as_str(),
                (tc.field.as_str(), tc.target.as_str()),
            )
        })
        .collect();
    for finding in &mut report.findings {
        for part in &mut finding.parts {
            if !part.instance.is_empty()
                && let Some(&(field, target)) = by_instance.get(part.instance.as_str())
            {
                part.field = field.to_owned();
                part.child = target.to_owned();
            }
        }
    }
    for stated in &mut report.stated {
        for part in &mut stated.parts {
            if !part.instance.is_empty()
                && let Some(&(field, target)) = by_instance.get(part.instance.as_str())
            {
                part.field = field.to_owned();
                part.child = target.to_owned();
            }
        }
    }
    for stated in &mut report.stated_matched_cuts {
        if !stated.instance.is_empty()
            && let Some(&(field, target)) = by_instance.get(stated.instance.as_str())
        {
            stated.field = field.to_owned();
            stated.child = target.to_owned();
        }
    }
    report.tested_children = tested_children;
}

/// The sign-off report of the layout of `files`, as main.py's `main` read
/// the files and `measure` measured them.
pub fn measure(files: &Files<'_>) -> Result<SignoffReport, Raised> {
    measure_with_children(files, &ChildInputs::default())
}

/// As [`measure`], also resolving verified direct tested children from
/// `children` (`--declarations`, `--tested`).
pub fn measure_with_children(
    files: &Files<'_>,
    children: &ChildInputs,
) -> Result<SignoffReport, Raised> {
    let library = (files.cells)()?;
    let read = Tree::decoded(&library).map_err(refused)?;
    let circuit = (files.circuit)()?;
    let package: Package = decoded(&circuit, "ledare.Package")?;
    let descriptor = (files.descriptor)()?;
    let pdk: Pdk = decoded(&descriptor, "ledare.Pdk")?;
    let filled = Configured::read(&(files.config)()?)?;
    if read.top != package.top {
        return Err(Raised::new(
            "ValueError",
            format!(
                "the cells are of {}, the circuit of {}",
                read.top, package.top
            ),
        ));
    }
    let top = read.top.clone();
    let tree = Tree::of(read, library).map_err(refused)?;
    let tested_children = resolve_tested_children(&tree, &package, &pdk.name, children)?;
    let mut w = begun(&top, &pdk.name, &filled);
    let tech = Tech::new(pdk.clone()).map_err(|e| Raised::from(python::tech_error(&e)))?;
    let records = signoff_records::records(&tree, &tech).map_err(records_error)?;
    w.merge(&records.encode_to_vec())?;
    let drawn = dummies(&tree);
    // The circuit and the descriptor as their messages encode, as main.py
    // handed the cells `SerializeToString()` of each, not as their files
    // hold them: a file's fields in another order, or a field given twice,
    // decode to the same message, which encodes as a serializer writes it.
    drop((circuit, descriptor));
    let cells = Cells::of_descriptor(tree, package.encode_to_vec(), &pdk.encode_to_vec(), tech)?;
    let answers = &filled.config;
    let finger_error = match cells.fingers() {
        Ok(_) => None,
        Err(Failure::Fingers(found)) => Some(found.to_string()),
        Err(failure) => return Err(failure.into()),
    };
    // The tap distance, by the configuration's answer, the descriptor's
    // copied, whose figures the cells hold as the rows draw by them, the
    // descriptor's (`Tech`), which the tool's agreement test holds equal.
    match &finger_error {
        Some(error) if filled.runs("tap_distance") => w.error("tap_distance", error.clone()),
        _ => {
            w.found.findings.extend(cells.tap_distance()?);
            w.checked("tap_distance");
        }
    }
    well_bias(&mut w, &package, &pdk, Some(&cells))?;
    match &finger_error {
        Some(error) if filled.runs("tap_contacts") => w.error("tap_contacts", error.clone()),
        _ => {
            let every = filled.filled("tap_contacts");
            w.found
                .findings
                .extend(cells.tap_contacts(&answers.tap_contacts, every)?);
            w.checked("tap_contacts");
        }
    }
    match &finger_error {
        Some(error) if filled.runs("butted_taps") => w.error("butted_taps", error.clone()),
        Some(_) => {}
        None if !filled.runs("butted_taps") => {}
        None => match cells.butted_measured(&answers.butted_taps) {
            Ok((found, held)) => {
                w.found.findings.extend(found);
                w.held.insert("butted_taps", held);
                w.checked("butted_taps");
            }
            Err(Failure::Rebuild(words)) => w.error("butted_taps", words),
            Err(failure) => return Err(failure.into()),
        },
    }
    match &finger_error {
        Some(error) if filled.runs("source_tap_distance") => {
            w.error("source_tap_distance", error.clone());
        }
        Some(_) => {}
        None => match cells.source_taps(&answers.source_tap_distance) {
            Ok((found, held)) => {
                w.found.findings.extend(found);
                w.held.insert("source_tap_distance", held);
                w.checked("source_tap_distance");
            }
            Err(Failure::Rebuild(words)) => w.error("source_tap_distance", words),
            Err(failure) => return Err(failure.into()),
        },
    }
    w.found
        .findings
        .extend(cells.guard_rings(&answers.guard_rings)?);
    w.held.insert("guard_rings", cells.guard_rings_held());
    w.checked("guard_rings");
    match &finger_error {
        Some(error) if filled.runs("u_shaped_diffusion") => {
            w.error("u_shaped_diffusion", error.clone());
        }
        Some(_) => {}
        None => {
            w.found
                .findings
                .extend(cells.u_shaped_diffusion(&answers.u_shaped_diffusion)?);
            w.held.insert("u_shaped_diffusion", cells.u_shaped_held());
            w.checked("u_shaped_diffusion");
        }
    }
    let every = filled.filled("contact_coverage");
    // Where the sources' and drains' figure is Ledare's estimate, the
    // regions that the rows record as drawn without a contact are left out.
    let recorded = filled.filled_field("contact_coverage", "diffusion_without_contact_nm");
    match cells.contact_coverage(&answers.contact_coverage, every, recorded) {
        Ok(found) => {
            w.found.findings.extend(found);
            w.checked("contact_coverage");
        }
        Err(Failure::Rebuild(words)) => w.error("contact_coverage", words),
        Err(failure) => return Err(failure.into()),
    }
    // The matched devices' cuts, found before the redundant cuts, as the
    // matched cuts' error is held for their turn.
    let mut cuts_found = false;
    let mut strip_error = None;
    if finger_error.is_none() && figures(&answers.matched_cuts) {
        match cells.matched_cuts() {
            Ok(_) => cuts_found = true,
            Err(Failure::Strips(found)) => strip_error = Some(found.to_string()),
            Err(failure) => return Err(failure.into()),
        }
    }
    w.merge(&cells.redundant_cuts_report(&answers.redundant_cuts)?)?;
    w.checked("redundant_cuts");
    // Every cell's record of its strips and plates, held to its drawing
    // once per cell whatever the block's groups.
    let unit_error = match cells.recorded_units() {
        Ok(()) => None,
        Err(failure @ Failure::Units(_)) => Some(failure),
        Err(failure) => return Err(failure.into()),
    };
    match (&finger_error, strip_error) {
        (Some(error), _) if filled.runs("matched_cuts") => w.error("matched_cuts", error.clone()),
        (_, Some(error)) => w.error("matched_cuts", error),
        _ => {
            let hazard = &answers.matched_cuts;
            let judged = if cuts_found {
                let guidelines: Vec<(String, String, String)> = answers
                    .matched_cut_guidelines
                    .iter()
                    .map(|g| (g.cut.clone(), g.layer.clone(), g.guideline.clone()))
                    .collect();
                cells.matched_judgements(hazard, &guidelines)?
            } else {
                Vec::new()
            };
            let found = cells.matched_findings(hazard)?;
            let stated = cells.matched_stated(hazard)?;
            // A record that falls short is the matched cuts' error, as they
            // read the record, once they have refused what they refuse;
            // where the PDK doesn't check them, the report isn't written.
            match unit_error {
                Some(failure) if filled.runs("matched_cuts") => {
                    w.error("matched_cuts", failure.python().1);
                }
                Some(failure) => return Err(failure.into()),
                None => {
                    w.found.matched_cut_guidelines.extend(judged);
                    w.found.findings.extend(found);
                    w.found.stated_matched_cuts.extend(stated);
                    w.checked("matched_cuts");
                }
            }
        }
    }
    match cells.resistor_routing(&answers.routing_over_resistors) {
        Ok(found) => {
            w.found.findings.extend(found);
            w.checked("routing_over_resistors");
        }
        Err(failure @ Failure::Units(_)) => {
            w.error("routing_over_resistors", failure.python().1);
        }
        Err(failure) => return Err(failure.into()),
    }
    // No later check reads the cells: their tree is released.
    drop(cells);
    circuit_checks(&mut w, &package, &pdk.name, files, Some(&drawn))?;
    attach_tested_children(&mut w.found, tested_children);
    Ok(w.found)
}

/// The cells and the circuit of `files` read and refused as `measure`
/// refuses them before it reads the PDK's files, and nothing else: their
/// messages, their tops compared, then the cells' tree made, as main.py's
/// `measure` compared the tops and made the Python cells before it filled
/// the answers (measuring.py, which asks it where the fill fails).
pub fn read_cells(files: &Files<'_>) -> Result<(), Raised> {
    let library = (files.cells)()?;
    let read = Tree::decoded(&library).map_err(refused)?;
    let package: Package = decoded(&(files.circuit)()?, "ledare.Package")?;
    if read.top != package.top {
        return Err(Raised::new(
            "ValueError",
            format!(
                "the cells are of {}, the circuit of {}",
                read.top, package.top
            ),
        ));
    }
    Tree::of(read, library).map_err(refused)?;
    Ok(())
}

/// The sign-off report of the circuit of `files` alone, for a sweep that
/// draws no layout, as main.py's `measure_circuit` measured it: the well
/// bias, then the device sizes, the MOS capacitors' gate area and the
/// speed-critical fanout.
pub fn measure_circuit(files: &Files<'_>) -> Result<SignoffReport, Raised> {
    let package: Package = decoded(&(files.circuit)()?, "ledare.Package")?;
    let pdk: Pdk = decoded(&(files.descriptor)()?, "ledare.Pdk")?;
    let filled = Configured::read(&(files.config)()?)?;
    let mut w = begun(&package.top, &pdk.name, &filled);
    well_bias(&mut w, &package, &pdk, None)?;
    circuit_checks(&mut w, &package, &pdk.name, files, None)?;
    Ok(w.found)
}

/// The records' errors as records.py raised them until step 15j.
fn records_error(failure: signoff_records::Failure) -> Raised {
    use signoff_records::Failure;
    match failure {
        Failure::Overflow => Raised::new("OverflowError", python::PAST_64_BITS),
        Failure::Empty(empty) => Raised::new("ValueError", empty.to_string()),
        Failure::Tech(failure) => python::tech_error(&failure).into(),
    }
}

/// The dummies that each cell of the library draws and its module's
/// netlist doesn't have, by the module's name, which is the cell's, the
/// last of a name (main.py's `dummies`).
fn dummies(tree: &Tree) -> HashMap<String, Vec<Device>> {
    let mut found = HashMap::new();
    for cell in &tree.library().cells {
        if let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) = &cell.body
            && !geometry.dummies.is_empty()
        {
            found.insert(cell.name.clone(), geometry.dummies.clone());
        }
    }
    found
}

/// Whether the PDK answers the matched cuts by a figure
/// (the matched cuts' Python's `figures`).
fn figures(hazard: &pdk_rust_proto::ledare::MatchedCuts) -> bool {
    matches!(
        &hazard.answer,
        Some(pdk_rust_proto::ledare::matched_cuts::Answer::Limits(limits))
            if !limits.enclosures.is_empty()
    )
}

/// The well bias's findings of the circuit and of the cells' second rings,
/// where there are cells, or its error, and the bodies and the rings that
/// it held: of cells whatever the answer, of the circuit alone where the
/// answer has it run (main.py's `check_well_bias`).
fn well_bias(
    w: &mut Writing<'_>,
    package: &Package,
    pdk: &Pdk,
    cells: Option<&Cells>,
) -> Result<(), Raised> {
    let filled = w.filled;
    let hazard = &filled.config.well_bias;
    let diodes: well_bias::Junctions = pdk
        .diode_classes
        .iter()
        .map(|c| (c.cell.clone(), c.junction.to_i32()))
        .collect();
    let bias = |e: well_bias::Error| Failure::Bias(e);
    // Each part's findings in the report as it is found, as the Python
    // extended them, before a later part's error.
    let runs = filled.runs("well_bias");
    let mut measured = || -> Result<Option<usize>, Failure> {
        if runs {
            w.found
                .findings
                .extend(well_bias::findings(package, hazard, &diodes).map_err(bias)?);
        }
        let mut rings = 0;
        if let Some(cells) = cells {
            w.found.findings.extend(cells.well_bias_rings(hazard)?);
            rings = cells.second_rings()?;
        }
        Ok(if cells.is_some() || runs {
            Some(well_bias::held(package, &diodes).map_err(bias)? + rings)
        } else {
            None
        })
    };
    match measured() {
        Ok(held) => {
            if let Some(held) = held {
                w.held.insert("well_bias", held);
            }
            w.checked("well_bias");
        }
        Err(Failure::Bias(well_bias::Error::Bias(words))) => w.error("well_bias", words),
        Err(failure) => return Err(failure.into()),
    }
    Ok(())
}

/// The last checks of the circuit, and the estimates that the checks held
/// (main.py's `check_circuit`): the device sizes, a transistor's by the
/// bins of the models of the PDK named `pdk`, the MOS capacitors' gate
/// area, with the dummies that the cells draw, `drawn`, and the
/// speed-critical fanout.
fn circuit_checks(
    w: &mut Writing<'_>,
    package: &Package,
    pdk: &str,
    files: &Files<'_>,
    drawn: Option<&HashMap<String, Vec<Device>>>,
) -> Result<(), Raised> {
    let filled = w.filled;
    let answers = &filled.config;
    let device_sizes = &answers.device_sizes;
    // The device sizes, by the bins of the PDK's models, read only where
    // the PDK answers the hazard by its classes' sizes.
    let sizes = if filled.runs("device_sizes") {
        let bins: ModelBins = decoded(&(files.bins)(pdk)?, "ledare.ModelBins")?;
        device_sizes::findings(package, device_sizes, &bins)
    } else {
        Ok(Vec::new())
    };
    match sizes {
        Ok(found) => {
            w.found.findings.extend(found);
            w.checked("device_sizes");
        }
        Err(device_sizes::Error::Sizes(words)) => w.error("device_sizes", words),
        Err(failure) => return Err(sizes_error(failure)),
    }
    let none = HashMap::new();
    let drawn = drawn.unwrap_or(&none);
    let capacitors_run = filled.runs("mos_capacitor_area");
    let capacitors = (|| -> Result<usize, mos_capacitors::Error> {
        if capacitors_run {
            w.found.findings.extend(mos_capacitors::findings(
                package,
                &answers.mos_capacitor_area,
                drawn,
            )?);
        }
        mos_capacitors::held(package, drawn)
    })();
    match capacitors {
        Ok(held) => {
            w.held.insert("mos_capacitor_area", held);
            w.checked("mos_capacitor_area");
        }
        Err(mos_capacitors::Error::Spice(words)) => w.error("mos_capacitor_area", words),
        Err(failure) => return Err(capacitors_error(failure)),
    }
    let fanout_runs = filled.runs("speed_critical_fanout");
    let fanout = (|| -> Result<usize, speed_critical_fanout::Error> {
        if fanout_runs {
            w.found.findings.extend(speed_critical_fanout::findings(
                package,
                &answers.speed_critical_fanout,
            )?);
        }
        speed_critical_fanout::held(package)
    })();
    match fanout {
        Ok(held) => {
            w.held.insert("speed_critical_fanout", held);
            w.checked("speed_critical_fanout");
        }
        Err(speed_critical_fanout::Error::Spice(words)) => {
            w.error("speed_critical_fanout", words);
        }
        Err(failure) => return Err(fanout_error(failure)),
    }
    record_estimated(w);
    Ok(())
}

fn sizes_error(failure: device_sizes::Error) -> Raised {
    use device_sizes::Error;
    match failure {
        Error::Sizes(words) => Raised::new(
            "ledare.signoff.device_sizes.device_sizes.DeviceSizesError",
            words,
        ),
        Error::Missing(name) => python::key_error(&name).into(),
        Error::Unorderable => Raised::new(
            "TypeError",
            "'<' not supported between instances of 'Device' and 'Device'",
        ),
        Error::NoBins => Raised::new("IndexError", "list index out of range"),
        Error::Recursion => Raised::new("RecursionError", "maximum recursion depth exceeded"),
    }
}

fn capacitors_error(failure: mos_capacitors::Error) -> Raised {
    use mos_capacitors::Error;
    match failure {
        Error::Spice(words) => Raised::new(
            "ledare.signoff.mos_capacitors.mos_capacitors.MosCapacitorError",
            words,
        ),
        Error::Missing(name) => python::key_error(&name).into(),
        Error::Quantity(words) => Raised::new("ledare.quantity.quantity.QuantityError", words),
        Error::ZeroDivision => Raised::new("ZeroDivisionError", "float division by zero"),
        Error::Recursion => Raised::new("RecursionError", "maximum recursion depth exceeded"),
    }
}

fn fanout_error(failure: speed_critical_fanout::Error) -> Raised {
    use speed_critical_fanout::Error;
    match failure {
        Error::Spice(words) => Raised::new(
            "ledare.signoff.speed_critical_fanout.speed_critical_fanout.FanoutError",
            words,
        ),
        Error::Missing(name) => python::key_error(&name).into(),
        Error::ZeroDivision => Raised::new("ZeroDivisionError", "division by zero"),
        Error::Recursion => Raised::new("RecursionError", "maximum recursion depth exceeded"),
    }
}

/// Records each of Ledare's estimates that a check that ran held, in the
/// catalogue's order, with how many items it held to it: of a hazard that
/// a check counted, that many, of every other its findings; and each
/// estimate of a check that couldn't measure the cell, as holding none
/// (main.py's `record_estimated`).
fn record_estimated(w: &mut Writing<'_>) {
    let fills = &w.filled.config.fills;
    let errored: Vec<&str> = w.found.errors.iter().map(|e| e.hazard.as_str()).collect();
    let mut hazards: Vec<String> = Vec::new();
    for fill in fills {
        let hazard = fill.hazard.as_str();
        let ran = w.found.checked.iter().any(|c| c == hazard) || errored.contains(&hazard);
        if ran && !hazards.iter().any(|h| h == hazard) {
            hazards.push(hazard.to_owned());
        }
    }
    // A hazard that ran is one of the fourteen, which `HAZARDS` holds in the
    // catalogue's order.
    hazards.sort_by_key(|h| HAZARDS.iter().position(|o| o == h).unwrap_or(usize::MAX));
    let errored: Vec<String> = errored.into_iter().map(str::to_owned).collect();
    for hazard in &hazards {
        for fill in fills.iter().filter(|f| &f.hazard == hazard) {
            let count = if errored.contains(hazard) {
                0
            } else {
                match w.held.get(hazard.as_str()) {
                    Some(&held) => held,
                    None => w
                        .found
                        .findings
                        .iter()
                        .filter(|f| &f.hazard == hazard)
                        .count(),
                }
            };
            let mut words = fill.clone();
            words.held = count as _;
            w.found.estimated.push(words);
            for finding in w.found.findings.iter_mut().filter(|f| &f.hazard == hazard) {
                finding.estimate = fill.estimate.clone();
            }
        }
    }
}
