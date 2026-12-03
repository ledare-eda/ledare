// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off checks' program in Rust (proposals/done/layout_in_rust.md, step
//! 15g6), which writes a layout's sign-off report as main.py, the Python
//! program that step 15g6b deleted, wrote it, with
//! no Python: of its cells' message, its circuit, its PDK's descriptor and
//! its answers file, the catalogue filled from Ledare's estimates with the
//! fills' records (`measure`); and of the circuit alone, for a sweep that
//! draws no layout (`measure_circuit`). Each check runs on its crate in
//! main.py's order, an error that main.py caught in the report's `errors`,
//! in its words, and one that it let through the program's error, by the
//! class and the words that Python raised (`Raised`).

use std::collections::HashMap;

use buffa::{DecodeOptions, Message};
use cell_tree::{Refusal, Tree};
use circuit_rust_proto::ledare::{Device, Package};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use fill_mirrored_rust_proto::ledare::fill::FillMirrored;
use fill_removed_rust_proto::ledare::fill::{FillRemoved, PathStep};
use model_bins_rust_proto::ledare::ModelBins;
use pdk_rust_proto::ledare::Pdk;
use report_rust_proto::ledare::{
    MirroredFill, MirroredFillLayer, RemovedFill, RemovedLayer, SignoffError, SignoffReport,
};
use signoff_answers_rust_proto::ledare::SignoffAnswers;
use signoff_cells::{Cells, Failure, python};
use signoff_hazards::Answer;
use signoff_rust_proto::ledare::Signoff;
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
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
        .map_err(|_| decode_error(kind))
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

/// `report` with the layout's mirrored-across-middle fill counts from
/// `mirrored` (ledare/layout/fill/fill_mirrored.proto), where `across_middle`
/// is true (`SignoffReport.mirrored_fill`); leaves `report.mirrored_fill`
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
/// it: the cells' message, the circuit, the PDK's descriptor, its answers
/// file, and its MOSFET cells' models' bins, read where the device sizes
/// ask for them, by the name of the PDK that the descriptor names, as
/// main.py's `model_bins.load(pdk.name)` found them.
pub struct Files<'a> {
    pub cells: &'a dyn Fn() -> Result<Vec<u8>, Raised>,
    pub circuit: &'a dyn Fn() -> Result<Vec<u8>, Raised>,
    pub descriptor: &'a dyn Fn() -> Result<Vec<u8>, Raised>,
    pub answers: &'a dyn Fn() -> Result<Vec<u8>, Raised>,
    pub bins: &'a dyn Fn(&str) -> Result<Vec<u8>, Raised>,
}

/// The catalogue filled, as an answers file keeps it: the answers, each
/// hazard's member of its answer, and the fills, in their order.
struct Filled {
    answers: Signoff,
    answered: Vec<Answer>,
    fills: Vec<EstimatedFigure>,
}

impl Filled {
    fn read(bytes: &[u8]) -> Result<Filled, Raised> {
        let file: SignoffAnswers = decoded(bytes, "ledare.SignoffAnswers")?;
        let answers = file.answers.as_option().cloned().unwrap_or_default();
        let answered = signoff_hazards::answered(&answers.encode_to_vec())
            .ok_or_else(|| decode_error("ledare.Signoff"))?;
        Ok(Filled {
            answers,
            answered,
            fills: file.fills,
        })
    }

    /// Whether the answer of `hazard` has Ledare's check run: by what the
    /// check reads (main.py's `_runs`).
    fn runs(&self, hazard: &str) -> bool {
        self.answered
            .iter()
            .any(|a| a.hazard == hazard && a.member.as_deref() == Some("limits"))
    }

    /// Whether an estimate filled a figure of `hazard`'s answer
    /// (`Filled.of`).
    fn filled(&self, hazard: &str) -> bool {
        self.fills.iter().any(|f| f.hazard == hazard)
    }
}

/// A report being written, with what each check held.
struct Writing<'f> {
    found: SignoffReport,
    held: HashMap<&'static str, usize>,
    filled: &'f Filled,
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

/// The report's beginning (the crate `signoff_report`): the hazards that
/// the catalogue answers as unchecked.
fn begun<'f>(cell: &str, pdk: &str, filled: &'f Filled) -> Writing<'f> {
    Writing {
        found: signoff_report::report(cell, pdk, &filled.answered),
        held: HashMap::new(),
        filled,
    }
}

/// The sign-off report of the layout of `files`, as main.py's `main` read
/// the files and `measure` measured them.
pub fn measure(files: &Files<'_>) -> Result<SignoffReport, Raised> {
    let library = (files.cells)()?;
    let read = Tree::decoded(&library).map_err(refused)?;
    let circuit = (files.circuit)()?;
    let package: Package = decoded(&circuit, "ledare.Package")?;
    let descriptor = (files.descriptor)()?;
    let pdk: Pdk = decoded(&descriptor, "ledare.Pdk")?;
    let filled = Filled::read(&(files.answers)()?)?;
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
    let mut w = begun(&top, &pdk.name, &filled);
    let tap_distance_runs = matches!(
        pdk.signoff.tap_distance.answer,
        Some(pdk_rust_proto::ledare::tap_distance::Answer::Limits(_))
    );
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
    let answers = &filled.answers;
    let finger_error = match cells.fingers() {
        Ok(_) => None,
        Err(Failure::Fingers(found)) => Some(found.to_string()),
        Err(failure) => return Err(failure.into()),
    };
    // The tap distance, by the descriptor's own answer.
    match &finger_error {
        Some(error) if tap_distance_runs => w.error("tap_distance", error.clone()),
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
        None => {
            w.found
                .findings
                .extend(cells.butted_taps(&answers.butted_taps)?);
            w.held.insert("butted_taps", cells.butted_held()?);
            w.checked("butted_taps");
        }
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
    w.found
        .findings
        .extend(cells.contact_coverage(&answers.contact_coverage, every)?);
    w.checked("contact_coverage");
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
    match (&finger_error, strip_error) {
        (Some(error), _) if filled.runs("matched_cuts") => w.error("matched_cuts", error.clone()),
        (_, Some(error)) => w.error("matched_cuts", error),
        _ => {
            let hazard = &answers.matched_cuts;
            if cuts_found {
                let guidelines: Vec<(String, String, String)> = answers
                    .package_guidelines
                    .matched_cuts
                    .iter()
                    .map(|g| (g.cut.clone(), g.layer.clone(), g.guideline.clone()))
                    .collect();
                w.found
                    .matched_cut_guidelines
                    .extend(cells.matched_judgements(hazard, &guidelines)?);
            }
            w.found.findings.extend(cells.matched_findings(hazard)?);
            w.found
                .stated_matched_cuts
                .extend(cells.matched_stated(hazard)?);
            w.checked("matched_cuts");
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
    let filled = Filled::read(&(files.answers)()?)?;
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
    let hazard = &filled.answers.well_bias;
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
    let answers = &filled.answers;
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
    let filled = w.filled;
    let errored: Vec<&str> = w.found.errors.iter().map(|e| e.hazard.as_str()).collect();
    let mut hazards: Vec<String> = Vec::new();
    for fill in &filled.fills {
        let hazard = fill.hazard.as_str();
        let ran = w.found.checked.iter().any(|c| c == hazard) || errored.contains(&hazard);
        if ran && !hazards.iter().any(|h| h == hazard) {
            hazards.push(hazard.to_owned());
        }
    }
    hazards.sort_by_key(|h| signoff_hazards::field_index(h).unwrap_or(usize::MAX));
    let errored: Vec<String> = errored.into_iter().map(str::to_owned).collect();
    for hazard in &hazards {
        for fill in filled.fills.iter().filter(|f| &f.hazard == hazard) {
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
