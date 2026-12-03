// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A sweep's record, a `SweepReport`, assembled of its variants' reports,
//! as sweep_table.py assembled it: each variant in the sweep's order, of
//! its reports' files, a spec check's shards merged as a check's readers
//! merge them (`reading::merges`), the layout's size its cells' box, and
//! each other report's bytes; each failure of a report in its report's
//! field for why, or in `check_errors` where it has none (`record_failure`);
//! each variant's own error; its child variants; and what the sweep's own
//! file declines and overrides of Ledare's estimates. And the record in
//! protobuf's text format, as Python's protobuf writes it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use buffa::{DecodeOptions, Message};
use buffa_descriptor::generated::descriptor::{DescriptorProto, FileDescriptorSet};
use buffa_descriptor::{DescriptorPool, DynamicMessage};
use cell_library::BodyRead;
use exceptions_rust_proto::ledare::TakenEstimates;
use geometry::{Rect, Transform};
use spec_report_rust_proto::ledare::SpecReport;
use sweep_rust_proto::ledare::{SweepReport, VariantReport};

use crate::render::{Error, UNBUILT};
use crate::textproto;

/// The descriptors of sweep.proto and of every file that it imports, which
/// the build writes (BUILD.bazel's `sweep_descriptors`).
static DESCRIPTORS: &[u8] = include_bytes!(env!("SWEEP_DESCRIPTORS"));

/// Their pool.
pub static POOL: LazyLock<Arc<DescriptorPool>> = LazyLock::new(|| {
    Arc::new(DescriptorPool::decode(DESCRIPTORS).expect("sweep.proto's descriptors decode"))
});

/// The checks whose reports are spec reports, text, a shard a file.
const SPEC_CHECKS: [&str; 2] = ["schematic", "extracted"];

fn decoded<M: Message + Default>(bytes: &[u8], what: &str) -> Result<M, Error> {
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
        .map_err(|error| Error(format!("Error parsing message of {what}: {error}")))
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    std::fs::read(path).map_err(|error| Error(format!("{}: {error}", path.display())))
}

/// `text`, a `name` message in the text format, as Python's protobuf
/// reads it.
pub fn parsed<M: Message + Default>(name: &str, text: &str, what: &str) -> Result<M, Error> {
    let bytes =
        textproto::wire(&POOL, name, text).map_err(|error| Error(format!("{what}:{error}")))?;
    decoded(&bytes, what)
}

/// The pool by which the record is written in the text format: sweep.proto's
/// descriptors with each map's entry an ordinary message, so that a map is
/// a repeated field of its entries, which `reports::text_format` writes as
/// Python writes a map's, each entry's key and value where they aren't their
/// defaults, in the order of the wire's entries, which the record's
/// `BTreeMap`s write in their keys' order, as Python sorts a map's keys of
/// strs. `reports::text_format` finds a map's entry type of its message
/// only where the message is its file's first (`entry_type`, whose search
/// advances its iterator of the name's parts for each message that it
/// passes), which no map of the record's is: a fix there rebuilds the
/// runner, whose crate it is, and so every spec pool's actions, which this
/// change keeps as they are.
static TEXT_POOL: LazyLock<Arc<DescriptorPool>> = LazyLock::new(|| {
    fn plain(message: &mut DescriptorProto) {
        if let Some(options) = message.options.as_option_mut() {
            options.map_entry = None;
        }
        message.nested_type.iter_mut().for_each(plain);
    }
    let mut set = FileDescriptorSet::decode_from_slice(DESCRIPTORS)
        .expect("sweep.proto's descriptors decode");
    for file in &mut set.file {
        file.message_type.iter_mut().for_each(plain);
    }
    Arc::new(DescriptorPool::new(set).expect("sweep.proto's descriptors, their maps plain, link"))
});

/// `message`, a `name`, in the text format, as Python's protobuf writes
/// it (`text_format.MessageToString`).
pub fn text<M: Message>(name: &str, message: &M) -> String {
    let index = TEXT_POOL
        .message_index(name)
        .unwrap_or_else(|| panic!("sweep.proto's descriptors hold {name}"));
    let dynamic = DynamicMessage::decode_with_options(
        Arc::clone(&TEXT_POOL),
        index,
        &message.encode_to_vec(),
        &DecodeOptions::new().with_element_memory_limit(usize::MAX),
    )
    .expect("a message's own bytes decode");
    reports::text_format::text(&dynamic)
}

/// A spec check's report of its shards' files, merged as a check's readers
/// merge them, the shards in their paths' order.
fn spec_report(paths: &[PathBuf]) -> Result<SpecReport, Error> {
    let mut sorted: Vec<&PathBuf> = paths.iter().collect();
    sorted.sort();
    let mut shards = Vec::new();
    for path in sorted {
        let text = String::from_utf8(read(path)?)
            .map_err(|_| Error(format!("{}: not UTF-8", path.display())))?;
        shards.push(parsed::<SpecReport>(
            "ledare.SpecReport",
            &text,
            &path.display().to_string(),
        )?);
    }
    if shards.len() == 1 {
        return Ok(shards.remove(0));
    }
    let mut merged = reading::merges::merge(&shards).map_err(|error| Error(error.to_string()))?;
    if merged.len() != 1 {
        return Err(Error(format!(
            "{} shards of one check gave {} reports",
            paths.len(),
            merged.len()
        )));
    }
    Ok(merged.remove(0))
}

/// The box of the top cell of `library`, a `cell.proto` `Library`'s bytes,
/// as cell.py's `from_library(...).bbox` gives it: its shapes', pins' and
/// placements' boxes, each placement's that of its cell's box as its
/// transform puts it, a cell drawn elsewhere its pins'.
pub fn bounds(library: &[u8]) -> Result<Rect, Error> {
    let mut bodies = Vec::new();
    let read = cell_library::read_library(library, &mut bodies)
        .map_err(|_| Error("a library's message is malformed".to_owned()))?;
    let cells: HashMap<&str, &cell_library::CellRead<'_>> =
        read.cells.iter().map(|cell| (cell.name, cell)).collect();
    let mut found: HashMap<&str, Rect> = HashMap::new();
    let mut active: Vec<&str> = Vec::new();

    fn walk<'a>(
        name: &'a str,
        cells: &HashMap<&'a str, &'a cell_library::CellRead<'a>>,
        found: &mut HashMap<&'a str, Rect>,
        active: &mut Vec<&'a str>,
    ) -> Result<Rect, Error> {
        if let Some(bounds) = found.get(name) {
            return Ok(*bounds);
        }
        if active.contains(&name) {
            return Err(Error("maximum recursion depth exceeded".to_owned()));
        }
        let cell = cells
            .get(name)
            .ok_or_else(|| Error(format!("the library has no cell {name}")))?;
        active.push(name);
        let rect = |rect: &cell_library::Rect| Rect::new(rect.x0, rect.y0, rect.x1, rect.y1);
        let mut rects = Vec::new();
        match &cell.body {
            BodyRead::Drawn {
                shapes,
                placements,
                pins,
            } => {
                rects.extend(shapes.iter().map(|shape| rect(&shape.rect)));
                rects.extend(pins.iter().map(|pin| rect(&pin.rect)));
                for placement in placements {
                    let transform = Transform::checked(
                        placement.x,
                        placement.y,
                        i64::from(placement.rotation),
                        placement.mirror,
                    )
                    .map_err(|error| Error(error.to_string()))?;
                    let inner = walk(placement.cell, cells, found, active)?;
                    rects.push(
                        transform
                            .checked_rect(&inner)
                            .ok_or_else(|| Error("a coordinate past 64 bits".to_owned()))?,
                    );
                }
            }
            BodyRead::Elsewhere { pins, .. } => {
                rects.extend(pins.iter().map(|pin| rect(&pin.rect)));
            }
        }
        active.pop();
        let bounds = Rect::bounding(rects).ok_or_else(|| Error(format!("{name} is empty")))?;
        found.insert(name, bounds);
        Ok(bounds)
    }

    walk(read.top, &cells, &mut found, &mut active)
}

/// The field of a check's report that holds why the check couldn't
/// measure, as sweep_table.py's `_holder` finds it by the report's
/// descriptor: its `error`; an LVS report's `result`; its repeated
/// `errors`, a spec report's test errors or the sign-off report's reasons;
/// or none, of DRC's, symmetry's and the layout's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    Error,
    Result,
    TestErrors,
    SignoffErrors,
    None,
}

/// The holder of `check`'s report, or the error of a check that names no
/// report of the record.
pub fn holder(check: &str) -> Result<Holder, Error> {
    Ok(match check {
        "layout" | "drc" | "symmetry" | "parameters" => Holder::None,
        "lvs" => Holder::Result,
        "schematic" | "extracted" => Holder::TestErrors,
        "signoff" => Holder::SignoffErrors,
        "matching"
        | "electromigration"
        | "voltages"
        | "resistor_currents"
        | "high_voltage_wells"
        | "preferred_resistor_currents"
        | "poly_currents"
        | "narrow_poly"
        | "hot_carriers"
        | "diode_bias" => Holder::Error,
        other => {
            return Err(Error(format!(
                "'VariantReport' object has no report attribute '{other}'"
            )));
        }
    })
}

/// A check of `variant` whose report failed to build, `words` why, as
/// sweep_table.py's `record_failure` records it: in its report's field for
/// it, with its process, an LVS report's `result` making its column
/// `FAIL`; for a report without such a field, and for the layout, in the
/// record's `check_errors`, leaving the report unset.
pub fn record_failure(
    variant: &mut VariantReport,
    check: &str,
    words: &str,
    pdk: &str,
) -> Result<(), Error> {
    macro_rules! errored {
        ($field:ident) => {{
            let report = variant.$field.get_or_insert_default();
            report.pdk = pdk.to_owned();
            report.error = words.to_owned();
        }};
    }
    match holder(check)? {
        Holder::None => {
            variant
                .check_errors
                .insert(check.to_owned(), words.to_owned());
        }
        Holder::Result => {
            let report = variant.lvs.get_or_insert_default();
            report.pdk = pdk.to_owned();
            report.result = words.to_owned();
        }
        Holder::TestErrors => {
            let report = if check == "schematic" {
                variant.schematic.get_or_insert_default()
            } else {
                variant.extracted.get_or_insert_default()
            };
            report.pdk = pdk.to_owned();
            // No test's: every cell of the report is the error, and the
            // spec errors under the table list it.
            report
                .errors
                .push(spec_report_rust_proto::ledare::TestError {
                    test: UNBUILT.to_owned(),
                    message: words.to_owned(),
                    ..Default::default()
                });
        }
        Holder::SignoffErrors => {
            let report = variant.signoff.get_or_insert_default();
            report.pdk = pdk.to_owned();
            report.errors.push(report_rust_proto::ledare::SignoffError {
                reason: words.to_owned(),
                ..Default::default()
            });
        }
        Holder::Error => match check {
            "matching" => errored!(matching),
            "electromigration" => errored!(electromigration),
            "voltages" => errored!(voltages),
            "resistor_currents" => errored!(resistor_currents),
            "high_voltage_wells" => errored!(high_voltage_wells),
            "preferred_resistor_currents" => errored!(preferred_resistor_currents),
            "poly_currents" => errored!(poly_currents),
            "narrow_poly" => errored!(narrow_poly),
            "hot_carriers" => errored!(hot_carriers),
            _ => errored!(diode_bias),
        },
    }
    Ok(())
}

/// `bytes`, a report of `check`, merged into its field of `variant`, as
/// Python's `MergeFromString` merges it, which marks the field set.
fn merge(variant: &mut VariantReport, check: &str, bytes: &[u8]) -> Result<(), Error> {
    macro_rules! merged {
        ($field:ident) => {
            DecodeOptions::new()
                .with_element_memory_limit(usize::MAX)
                .merge_from_slice(variant.$field.get_or_insert_default(), bytes)
                .map_err(|error| {
                    Error(format!(
                        "Error parsing message of {check}'s report: {error}"
                    ))
                })
        };
    }
    match check {
        "drc" => merged!(drc),
        "lvs" => merged!(lvs),
        "symmetry" => merged!(symmetry),
        "matching" => merged!(matching),
        "electromigration" => merged!(electromigration),
        "signoff" => merged!(signoff),
        "voltages" => merged!(voltages),
        "resistor_currents" => merged!(resistor_currents),
        "high_voltage_wells" => merged!(high_voltage_wells),
        "preferred_resistor_currents" => merged!(preferred_resistor_currents),
        "poly_currents" => merged!(poly_currents),
        "narrow_poly" => merged!(narrow_poly),
        "hot_carriers" => merged!(hot_carriers),
        "diode_bias" => merged!(diode_bias),
        other => Err(Error(format!(
            "'VariantReport' object has no report attribute '{other}'"
        ))),
    }
}

/// The record of a sweep, as sweep_table.py's `assemble` makes it: each of
/// `variants`, in their order, then any other that a report names; its
/// reports' files, each (variant, check, path); each failure of a report,
/// by variant and check; each variant's own error; its child variants,
/// each (variant, field, label); what the sweep's own file declines and
/// overrides of Ledare's estimates; and the digests of the merged
/// parameters' files that the reader of an event file read, by path
/// (`events::Read`'s `digests`).
// Its arguments as sweep_table.py's `assemble` took them, each a part of
// the record, and the parameters' digests.
#[allow(clippy::too_many_arguments)]
pub fn assemble(
    block: &str,
    pdk: &str,
    variants: &[String],
    reports: &[(String, String, PathBuf)],
    failures: &BTreeMap<(String, String), String>,
    errors: &BTreeMap<String, String>,
    children: &[(String, String, String)],
    estimates: &[TakenEstimates],
    digests: &BTreeMap<PathBuf, String>,
) -> Result<SweepReport, Error> {
    let mut report = SweepReport {
        block: block.to_owned(),
        pdk: pdk.to_owned(),
        ..Default::default()
    };
    for taken in estimates {
        report
            .declined_estimates
            .extend(taken.declined.iter().cloned());
        for found in &taken.overridden {
            report
                .estimate_overrides
                .insert(found.estimate.clone(), found.value);
        }
    }
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut of = |report: &mut SweepReport, name: &str| -> usize {
        *by_name.entry(name.to_owned()).or_insert_with(|| {
            report.variants.push(VariantReport {
                name: name.to_owned(),
                ..Default::default()
            });
            report.variants.len() - 1
        })
    };
    for name in variants {
        of(&mut report, name);
    }
    // Each (variant, check)'s files, in the order that first names it.
    let mut grouped: Vec<((String, String), Vec<PathBuf>)> = Vec::new();
    for (variant, check, path) in reports {
        let key = (variant.clone(), check.clone());
        match grouped.iter_mut().find(|(found, _)| *found == key) {
            Some((_, paths)) => paths.push(path.clone()),
            None => grouped.push((key, vec![path.clone()])),
        }
    }
    for ((name, check), paths) in &grouped {
        let at = of(&mut report, name);
        let variant = &mut report.variants[at];
        if SPEC_CHECKS.contains(&check.as_str()) {
            let merged = spec_report(paths)?;
            if check == "schematic" {
                variant.schematic = merged.into();
            } else {
                variant.extracted = merged.into();
            }
        } else if check == "parameters" {
            // The variant's merged parameters, which the record holds by
            // their file's digest alone: the reader's, of the bytes that it
            // read and held to the event file's digest of the build's file
            // (`events::parameters_files`), or, of `<name>_all`'s action,
            // which Bazel gives the file that it built, the file's own.
            let [path] = paths.as_slice() else {
                return Err(Error(format!(
                    "{} files of {name}'s parameters, not one",
                    paths.len()
                )));
            };
            variant.parameters_sha256 = match digests.get(path) {
                Some(digest) => digest.clone(),
                None => sha256_hex(&read(path)?),
            };
        } else if check == "layout" {
            let [path] = paths.as_slice() else {
                return Err(Error(format!(
                    "{} files of {name}'s layout, not one",
                    paths.len()
                )));
            };
            let bounds = bounds(&read(path)?)?;
            // Of spans past 64 bits too, as Python's ints divide them.
            let (width, height) = bounds.spans();
            variant.width_um = python_format::true_divide_wide(width, 1000);
            variant.height_um = python_format::true_divide_wide(height, 1000);
        } else {
            let [path] = paths.as_slice() else {
                return Err(Error(format!(
                    "{} files of {name}'s {check}, not one",
                    paths.len()
                )));
            };
            merge(variant, check, &read(path)?)?;
        }
    }
    for ((name, check), words) in failures {
        let at = of(&mut report, name);
        record_failure(&mut report.variants[at], check, words, pdk)?;
    }
    for (name, words) in errors {
        let at = of(&mut report, name);
        report.variants[at].error = words.clone();
    }
    for (name, field, label) in children {
        let at = of(&mut report, name);
        report.variants[at]
            .children
            .insert(field.clone(), label.clone());
    }
    Ok(report)
}

/// The SHA-256 of `bytes`, in lowercase hex, as `hashlib.sha256` gives
/// its `hexdigest`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Each variant of `report` that `targets` names, "<variant>|<label>", with
/// the label of its own target, as its spec reports name their block
/// (`VariantReport.target`); the error of one that names no variant of it.
pub fn name_targets(report: &mut SweepReport, targets: &[String]) -> Result<(), Error> {
    for found in targets {
        let Some((name, label)) = found.split_once('|') else {
            return Err(Error(format!("--target {found}: not variant|label")));
        };
        let Some(variant) = report
            .variants
            .iter_mut()
            .find(|variant| variant.name == name)
        else {
            return Err(Error(format!("--target {found}: no variant {name}")));
        };
        variant.target = label.to_owned();
    }
    Ok(())
}

/// The lines under the table that say that the sweep's own estimates
/// failed to build, or none.
pub fn estimates_lines(report: &SweepReport) -> Vec<String> {
    if report.estimates_error.is_empty() {
        return Vec::new();
    }
    vec![
        String::new(),
        "Estimates: the sweep's own declines and overrides of Ledare's estimates failed to \
         build, so the legend can't say which are the sweep's:"
            .to_owned(),
        format!("  {}", crate::render::last_line(&report.estimates_error)),
    ]
}

/// The lines under the table that name each variant's child variants, a
/// line each, or none.
pub fn child_lines(report: &SweepReport) -> Vec<String> {
    let mut found = Vec::new();
    for variant in &report.variants {
        let mut children: Vec<(&String, &String)> = variant.children.iter().collect();
        children.sort();
        for (field, label) in children {
            found.push(format!("  {}: {field}: {label}", variant.name));
        }
    }
    if found.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![
        String::new(),
        "Child variants: the variants of the block's children that the sweep made, which each \
         variant places in place of the block's child:"
            .to_owned(),
    ];
    lines.extend(found);
    lines
}
