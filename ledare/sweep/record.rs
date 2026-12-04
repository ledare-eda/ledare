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
use buffa_descriptor::{DescriptorPool, DynamicMessage};
use cell_library::BodyRead;
use exceptions_rust_proto::ledare::TakenEstimates;
use geometry::{Rect, Transform};
use spec_report_rust_proto::ledare::SpecReport;
use sweep_rust_proto::ledare::{SweepKey, SweepPdk, SweepReport, SweepRun, VariantReport};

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

/// A file of a report or of an entry's own: its path, by which the reader
/// places it, and, of a file that a build's events name, what they record of
/// it (`events::Recorded`). The reader reads its bytes when it parses them,
/// one file at a time, and keeps what the record needs of them, never the
/// bytes (`taken`); of a file that a build's events name, it holds the bytes
/// that it parses to the build's digest of it, so that the bytes that it
/// parses are the ones that it verified, and no file that a later build put
/// at its path is read as the build's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub path: PathBuf,
    pub recorded: Option<crate::events::Recorded>,
}

impl Loaded {
    /// A file that the arguments name, by its path, of `<name>_all`'s
    /// action, which Bazel gives the files that it built.
    pub fn given(path: PathBuf) -> Loaded {
        Loaded {
            path,
            recorded: None,
        }
    }

    /// The file's bytes, read now; of a file that a build's events name,
    /// held to what they record of it (`events::Recorded::judge`), and
    /// `Ok(Err(why))` where they aren't the build's or can't be read, as a
    /// later build replaced or removed it after the reader verified it, which
    /// is its check's failure, never its report. Of a file that the arguments
    /// name, the error that it can't be read, as before.
    pub fn taken(&self) -> Result<Result<Vec<u8>, String>, Error> {
        let Some(recorded) = &self.recorded else {
            return read(&self.path).map(Ok);
        };
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) => return Ok(Err(recorded.unread(&self.path, &error.to_string()))),
        };
        let found = recorded.digest_of(&bytes);
        Ok(recorded
            .judge(&self.path, bytes.len() as u64, found.as_deref())
            .map(|()| bytes))
    }

    /// The file's bytes, read now, as `taken` takes them, or why not.
    pub fn bytes(&self) -> Result<Vec<u8>, Error> {
        self.taken()?.map_err(Error)
    }
}

/// An entry's own file, parsed of the bytes that the reader read of it once
/// and, of a build's events, held to the build's digest of it: a key's or the
/// other runs' (`SweepKey`), or the PDK's (`SweepPdk`).
#[derive(Clone, Debug, PartialEq)]
pub enum Own {
    Key(SweepKey),
    Pdk(SweepPdk),
}

impl Own {
    /// The own file of `check`'s entry of `variant`, `file`, read once and
    /// parsed: of the sweep's entry of its PDK (`events::PDK`, of no
    /// variant), a `SweepPdk`, else a `SweepKey`; or why it can't be read.
    pub fn read(variant: &str, check: &str, file: &Loaded) -> Result<Own, Error> {
        let bytes = file.bytes()?;
        let what = file.path.display().to_string();
        let unread = |words: &str| Error(format!("its file {what} can't be read: {words}"));
        let text = std::str::from_utf8(&bytes).map_err(|_| unread("not UTF-8"))?;
        Ok(if variant.is_empty() && check == crate::events::PDK {
            Own::Pdk(parsed("ledare.SweepPdk", text, &what).map_err(|Error(words)| unread(&words))?)
        } else {
            Own::Key(parsed("ledare.SweepKey", text, &what).map_err(|Error(words)| unread(&words))?)
        })
    }
}

/// `text`, a `name` message in the text format, as Python's protobuf
/// reads it.
pub fn parsed<M: Message + Default>(name: &str, text: &str, what: &str) -> Result<M, Error> {
    let bytes =
        textproto::wire(&POOL, name, text).map_err(|error| Error(format!("{what}:{error}")))?;
    decoded(&bytes, what)
}

/// `message`, a `name`, in the text format, as Python's protobuf writes
/// it (`text_format.MessageToString`).
pub fn text<M: Message>(name: &str, message: &M) -> String {
    let index = POOL
        .message_index(name)
        .unwrap_or_else(|| panic!("sweep.proto's descriptors hold {name}"));
    let dynamic = DynamicMessage::decode_with_options(
        Arc::clone(&POOL),
        index,
        &message.encode_to_vec(),
        &DecodeOptions::new().with_element_memory_limit(usize::MAX),
    )
    .expect("a message's own bytes decode");
    reports::text_format::text(&dynamic)
}

/// A spec check's report of its shards' files, merged as a check's readers
/// merge them, the shards in their paths' order, each shard's file read and
/// parsed in turn; or why a shard's bytes aren't the build's (`Loaded::taken`).
fn spec_report(files: &[&Loaded]) -> Result<Result<SpecReport, String>, Error> {
    let mut sorted: Vec<&Loaded> = files.to_vec();
    sorted.sort_by(|one, other| one.path.cmp(&other.path));
    let mut shards = Vec::new();
    for file in sorted {
        let bytes = match file.taken()? {
            Ok(bytes) => bytes,
            Err(why) => return Ok(Err(why)),
        };
        let text = String::from_utf8(bytes)
            .map_err(|_| Error(format!("{}: not UTF-8", file.path.display())))?;
        shards.push(parsed::<SpecReport>(
            "ledare.SpecReport",
            &text,
            &file.path.display().to_string(),
        )?);
    }
    if shards.len() == 1 {
        return Ok(Ok(shards.remove(0)));
    }
    let mut merged = reading::merges::merge(&shards).map_err(|error| Error(error.to_string()))?;
    if merged.len() != 1 {
        return Err(Error(format!(
            "{} shards of one check gave {} reports",
            files.len(),
            merged.len()
        )));
    }
    Ok(Ok(merged.remove(0)))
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

/// `files`, the files of `check`'s report of the variant `name`, merged into
/// its record, `variant`, each file's bytes read now and parsed, one file at
/// a time, and what the record needs of them kept, never the bytes; or why
/// the bytes of one that a build's events name aren't the build's
/// (`Loaded::taken`), which is the check's failure.
fn merged(
    variant: &mut VariantReport,
    name: &str,
    check: &str,
    files: &[&Loaded],
) -> Result<Result<(), String>, Error> {
    macro_rules! taken {
        ($file:expr) => {
            match $file.taken()? {
                Ok(bytes) => bytes,
                Err(why) => return Ok(Err(why)),
            }
        };
    }
    if SPEC_CHECKS.contains(&check) {
        let merged = match spec_report(files)? {
            Ok(merged) => merged,
            Err(why) => return Ok(Err(why)),
        };
        if check == "schematic" {
            variant.schematic = merged.into();
        } else {
            variant.extracted = merged.into();
        }
        return Ok(Ok(()));
    }
    let [file] = files else {
        return Err(Error(format!(
            "{} files of {name}'s {check}, not one",
            files.len()
        )));
    };
    if check == "parameters" {
        // The variant's merged parameters, which the record holds by their
        // file's digest alone: the SHA-256 of the bytes that the reader read
        // of it, which, of a build's events, it held to the build's digest of
        // the file, or, of `<name>_all`'s action, which Bazel gives the file
        // that it built, the file's own.
        variant.parameters_sha256 = sha256_hex(&taken!(file));
    } else if check == "layout" {
        let bounds = bounds(&taken!(file))?;
        // Of spans past 64 bits too, as Python's ints divide them.
        let (width, height) = bounds.spans();
        variant.width_um = python_format::true_divide_wide(width, 1000);
        variant.height_um = python_format::true_divide_wide(height, 1000);
    } else {
        merge(variant, check, &taken!(file))?;
    }
    Ok(Ok(()))
}

/// The record of a sweep, as sweep_table.py's `assemble` makes it: each of
/// `variants`, in their order, then any other that a report names; its
/// reports' files, each (variant, check, file), each read when it is parsed
/// (`Loaded`); each failure of a report, by variant and check; each
/// variant's own error; its child variants, each (variant, field, label); and
/// what the sweep's own file declines and overrides of Ledare's estimates.
// Its arguments as sweep_table.py's `assemble` took them, each a part of
// the record.
#[allow(clippy::too_many_arguments)]
pub fn assemble(
    block: &str,
    pdk: &str,
    variants: &[String],
    reports: &[(String, String, Loaded)],
    failures: &BTreeMap<(String, String), String>,
    errors: &BTreeMap<String, String>,
    children: &[(String, String, String)],
    estimates: &[TakenEstimates],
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
    let mut grouped: Vec<((String, String), Vec<&Loaded>)> = Vec::new();
    for (variant, check, file) in reports {
        let key = (variant.clone(), check.clone());
        match grouped.iter_mut().find(|(found, _)| *found == key) {
            Some((_, files)) => files.push(file),
            None => grouped.push((key, vec![file])),
        }
    }
    // Each file read when it is parsed, one at a time, and what the record
    // needs of it kept, never its bytes; a file of a build's events whose
    // bytes aren't the build's then, as a later build replaced it after the
    // reader verified it, its check's failure, never its report.
    for ((name, check), files) in &grouped {
        let at = of(&mut report, name);
        if let Err(why) = merged(&mut report.variants[at], name, check, files)? {
            record_failure(&mut report.variants[at], check, &why, pdk)?;
        }
    }
    for ((name, check), words) in failures {
        let at = of(&mut report, name);
        if holder(check).is_ok() {
            record_failure(&mut report.variants[at], check, words, pdk)?;
        } else {
            // A key whose field the reader can't tell, as the PDK's entry
            // didn't build, named by itself (`by_field`).
            report.variants[at]
                .check_errors
                .insert(check.clone(), words.clone());
        }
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

/// Reports' files, each (variant, check, file), each of the bytes of one
/// read (`Loaded`).
pub type Reports = Vec<(String, String, Loaded)>;

/// Failures' words, by (variant, check).
pub type Failures = BTreeMap<(String, String), String>;

/// What a sweep's entries of keys of the PDK's list say: each variant's
/// key's file, by (variant, key), and the sweep's PDK's entry's file, where
/// it built.
#[derive(Clone, Debug, Default)]
pub struct Keyed {
    pub keys: BTreeMap<(String, String), SweepKey>,
    pub pdk: Option<SweepPdk>,
    /// Of a reader of a build's events, the sweep's variants' prefix's
    /// path in the output tree but the variant's, and the process,
    /// `<package>/<sweep>_` and `<pdk>` (`Keyed::of_sweep`), by which it
    /// makes a variant's runs' reports' paths of the PDK's entry's
    /// (`SweepRun.stem`), or of another variant's.
    pub prefix: Option<(String, String)>,
}

/// The check of a variant's entry of the runs of its sign-off reports that
/// no key that the sweep tabulates answers (`_sweep_runs_entry_test`).
pub const OTHER_RUNS: &str = "_runs";

/// The checks of a variant's entries of Ledare's own reports, the layout's
/// and the parameters', which the reader places by their checks. Every other
/// entry of a variant's is a key's or the other runs', whose reports and
/// failures it places by the runs that its files name alone, never by the
/// key's name.
pub const OWN_CHECKS: [&str; 7] = [
    "schematic",
    "layout",
    "lvs",
    "extracted",
    "symmetry",
    "matching",
    "parameters",
];

/// Whether the entry of `check` of `variant` is one of a variant's sign-off,
/// a key's or the other runs', which builds its runs' reports beside its own
/// file of them: as the sweep's manifest names it, never as what the build
/// says of it, so that no file that the build's events leave out makes it
/// another's.
pub fn is_signoff(variant: &str, check: &str) -> bool {
    !variant.is_empty() && !OWN_CHECKS.contains(&check)
}

impl Keyed {
    /// What the entries' own files, `owns`, say, each (variant, check,
    /// file) parsed of the bytes that the reader read of it once (`Own`): a
    /// key's `SweepKey` of each variant's, and the PDK's `SweepPdk` of the
    /// sweep's own.
    pub fn of(owns: Vec<(String, String, Own)>) -> Keyed {
        let mut keyed = Keyed::default();
        for (variant, check, own) in owns {
            match own {
                Own::Pdk(pdk) => keyed.pdk = Some(pdk),
                Own::Key(key) => {
                    keyed.keys.insert((variant, check), key);
                }
            }
        }
        keyed
    }

    /// The prefix of a sweep's variants' paths, of its label as its
    /// manifest names it (`@@//<package>:<sweep>`, or of another
    /// repository, `@@<repository>//...`), and its process.
    pub fn of_sweep(&mut self, sweep: &str, pdk: &str) {
        let label = sweep.trim_start_matches('@');
        let Some((repository, rest)) = label.split_once("//") else {
            return;
        };
        let Some((package, name)) = rest.split_once(':') else {
            return;
        };
        let root = if repository.is_empty() {
            String::new()
        } else {
            format!("../{repository}/")
        };
        let base = if package.is_empty() {
            format!("{root}{name}_")
        } else {
            format!("{root}{package}/{name}_")
        };
        self.prefix = Some((base, pdk.to_owned()));
    }

    /// The path of `variant`'s prefix, `<package>/<sweep>_<variant>_<pdk>`.
    fn prefix_of(&self, variant: &str) -> Option<String> {
        self.prefix
            .as_ref()
            .map(|(base, pdk)| format!("{base}{variant}_{pdk}"))
    }

    /// The runs that `check`'s entry of `variant` builds, and whether each
    /// names its report's path: as its own file names them; else as the
    /// PDK's entry names them, which the PDK's list gives each variant alike,
    /// each report's path of the variant's prefix and its stem; else as
    /// another variant's entry of the check names them, each report's path
    /// of its own made the variant's; None where no file names them.
    fn runs(&self, variant: &str, check: &str) -> Option<(Vec<SweepRun>, bool)> {
        if let Some(found) = self.keys.get(&(variant.to_owned(), check.to_owned())) {
            return Some((found.runs.clone(), true));
        }
        let mine = self.prefix_of(variant);
        if let Some(pdk) = &self.pdk {
            let named = if check == OTHER_RUNS {
                Some(pdk.others.as_slice())
            } else {
                pdk.keys
                    .iter()
                    .find(|found| found.key == check)
                    .map(|found| found.runs.as_slice())
            };
            if let Some(named) = named {
                let mut runs = named.to_vec();
                let mut paths = mine.is_some();
                for run in &mut runs {
                    match &mine {
                        Some(mine) if !run.stem.is_empty() => {
                            run.report = format!("{mine}{}", run.stem);
                        }
                        _ => paths = false,
                    }
                }
                return Some((runs, paths));
            }
        }
        let ((other, _), found) = self.keys.iter().find(|((_, found), _)| found == check)?;
        let mut runs = found.runs.clone();
        let theirs = self.prefix_of(other);
        let mut paths = mine.is_some() && theirs.is_some();
        for run in &mut runs {
            match (&mine, &theirs) {
                (Some(mine), Some(theirs)) if run.report.starts_with(theirs.as_str()) => {
                    run.report = format!("{mine}{}", &run.report[theirs.len()..]);
                }
                _ => paths = false,
            }
        }
        Some((runs, paths))
    }
}

/// Keys together: `a`, `a and b`, `a, b and c`.
fn keys_together(keys: &[&str]) -> String {
    match keys {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

// The names of failures that no field of the record holds, in its
// `check_errors`, each of words with a space, which no field of
// `VariantReport` and no key holds, so that the table never reads one as a
// field's column's failure.

/// Of a run that fills no field: `run of <its keys>`.
fn run_name(run: &SweepRun) -> String {
    let keys: Vec<&str> = run.keys.iter().map(String::as_str).collect();
    format!("run of {}", keys_together(&keys))
}

/// Of several runs of one entry, which of them failed it can't be told:
/// `runs of <their keys>`.
fn runs_name(runs: &[&SweepRun]) -> String {
    let mut keys: Vec<&str> = Vec::new();
    for key in runs.iter().flat_map(|run| &run.keys) {
        if !keys.contains(&key.as_str()) {
            keys.push(key);
        }
    }
    format!("runs of {}", keys_together(&keys))
}

/// Of entries whose runs no file names, or that build no run:
/// `entry of <key>`, `entries of <keys>`, or of the variant's entry of the
/// other runs, `entry of other runs`.
fn entries_name(checks: &[&str]) -> String {
    let named: Vec<&str> = checks
        .iter()
        .map(|check| {
            if *check == OTHER_RUNS {
                "other runs"
            } else {
                check
            }
        })
        .collect();
    match named.as_slice() {
        [one] => format!("entry of {one}"),
        _ => format!("entries of {}", keys_together(&named)),
    }
}

/// Of an entry's reports that the reader can't place, as no file names
/// their runs: `reports of <key>`, or of the variant's entry of the other
/// runs, `reports of other runs`.
fn reports_name(check: &str) -> String {
    format!(
        "reports of {}",
        if check == OTHER_RUNS {
            "other runs"
        } else {
            check
        }
    )
}

/// Whether `output`, a failed action's primary output by its path in the
/// action's tree (`bazel-out/<configuration>/bin/...`), is one that the run
/// whose report is `report`, its path in the output tree, writes: each of a
/// run's outputs begins with its report's stem, as `<prefix>_voltages_` or
/// `<target>/<key>/` (ledare/signoff_reports.bzl).
fn writes(output: &str, report: &str) -> bool {
    let Some(stem) = report.strip_suffix("report.binpb") else {
        return false;
    };
    let tail = output.split_once("/bin/").map_or(output, |(_, tail)| tail);
    match tail.strip_prefix("external/") {
        Some(rest) => format!("../{rest}").starts_with(stem),
        None => tail.starts_with(stem),
    }
}

/// Whether `path`, a report's path on disk or in an action, is the file of
/// `report`, its path in the output tree (`File.short_path`), of the main
/// repository's or of another's (`../<repository>/...`, under `external/`).
fn is_report(path: &Path, report: &str) -> bool {
    if report.is_empty() {
        return false;
    }
    match report.strip_prefix("../") {
        Some(rest) => path.ends_with(Path::new("external").join(rest)),
        None => path.ends_with(report),
    }
}

/// The reports and failures of a sweep's entries placed in a variant's
/// record (`by_field`): each report by the field that it fills, each failure
/// by the field of the run that failed, and each failure that no field
/// holds, by the name of its runs' keys or of its entry, which `name_failures`
/// puts in `check_errors`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    pub reports: Reports,
    pub failures: Failures,
    pub named: Failures,
}

/// Each words of `said` once, by `place`.
fn add(found: &mut BTreeMap<(String, String), Vec<String>>, place: (String, String), said: String) {
    let words = found.entry(place).or_default();
    if !words.contains(&said) {
        words.push(said);
    }
}

fn joined(found: BTreeMap<(String, String), Vec<String>>) -> Failures {
    found
        .into_iter()
        .map(|(place, said)| (place, said.join("\n")))
        .collect()
}

/// The reports of a sweep's entries, each (variant, check, path), and their
/// failures, by (variant, check), with each failure's causes (`causes`, of
/// a build's events), placed in the record.
///
/// An entry of Ledare's own report goes by its check (`OWN_CHECKS`). Any
/// other's report goes in the field of the run that its own file names it of,
/// by its path, or, where its own file didn't build or can't be read, of the
/// one run that the PDK's entry, or another variant's, names of the entry:
/// never by the key's name, so that no report is read as another's message.
/// Each run's report goes once, though each of its keys' entries built it,
/// and a run's that fills no field, as another run of its family fills it,
/// nowhere; where no file tells its run, the reader leaves it out, as it can't
/// tell which field it fills, and names it by its path with why, on one line
/// of the entry's reports' name (`reports of ...`), which the table's list of
/// check errors shows, and goes on. A report that an entry that failed built,
/// of a run beside one that failed, goes as any other.
///
/// A failure of an entry is the failure of exactly its runs whose reports
/// aren't among the files that it built, as its own file names each run's
/// report by its path, whatever failed action the build names: each in the
/// field that it fills, or, where it fills none, named by its keys (`run of
/// ...`), with the failed actions of the entry's sign-off reports target that
/// write its outputs, where any do, else the entry's whole failure, so that a
/// failure that two runs share, as their pool's planned answers', which names
/// the one's outputs alone, fails both, and no run that built fails. Where
/// every report built, the failure is the entry's own (`entry of ...`). Where
/// no own file names its runs' reports, of one run, that run's; of several,
/// named by their keys together (`runs of ...`), never in a field. A status
/// entry, which builds no run, gives its failure to no run: where no other
/// entry of the variant says it, it is named by the status entries together
/// (`entries of ...`). Where no file names an entry's runs, its failure is
/// named by the entry (`entry of ...`). No such name is a field's, so that no
/// failure of a run that fills none marks a field's column.
pub fn by_field(
    reports: Reports,
    failures: Failures,
    causes: &BTreeMap<(String, String), Vec<crate::events::Said>>,
    keyed: &Keyed,
) -> Placed {
    let mut built: BTreeMap<(String, String), Vec<PathBuf>> = BTreeMap::new();
    for (variant, check, file) in &reports {
        built
            .entry((variant.clone(), check.clone()))
            .or_default()
            .push(file.path.clone());
    }
    let mut placed: Reports = Vec::new();
    let mut fields = BTreeMap::new();
    let mut named = BTreeMap::new();
    // Of each entry, each report that it built that the reader can't place,
    // by its path and why, which its record names on one line, so that the
    // table's list of check errors, which shows each one's last line, shows it.
    let mut unplaced: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (variant, check, file) in reports {
        if OWN_CHECKS.contains(&check.as_str()) {
            placed.push((variant, check, file));
            continue;
        }
        let path = &file.path;
        let field = match keyed.runs(&variant, &check) {
            None => Err(format!(
                "{}, as no file, the entry's own, the PDK's entry's nor another variant's, names \
                 its run",
                path.display()
            )),
            Some((runs, paths)) => {
                let by_path = if paths {
                    runs.iter().find(|run| is_report(path, &run.report))
                } else {
                    None
                };
                match (by_path, runs.as_slice()) {
                    (Some(run), _) | (None, [run]) => Ok(run.field.clone()),
                    (None, runs) => Err(format!(
                        "{}, as it is the report of none of the {} runs that the sweep's files \
                         name of the entry",
                        path.display(),
                        runs.len()
                    )),
                }
            }
        };
        match field {
            Ok(field) if field.is_empty() => {}
            Ok(field) => {
                // Each run's report once, by its path, though each of its
                // keys' entries built it.
                if !placed.iter().any(|(found, at, other)| {
                    *found == variant && *at == field && other.path == file.path
                }) {
                    placed.push((variant, field, file));
                }
            }
            Err(why) => {
                let found = unplaced.entry((variant, check)).or_default();
                if !found.contains(&why) {
                    found.push(why);
                }
            }
        }
    }
    for ((variant, check), why) in unplaced {
        add(
            &mut named,
            (variant, reports_name(&check)),
            format!(
                "the reader can't tell which field of the record each report that the entry built \
                 fills, and leaves it out: {}",
                why.join("; ")
            ),
        );
    }
    let mut statuses: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    let none = Vec::new();
    for ((variant, check), said) in failures {
        if OWN_CHECKS.contains(&check.as_str()) {
            add(&mut fields, (variant, check), said);
            continue;
        }
        let Some((runs, paths)) = keyed.runs(&variant, &check) else {
            add(&mut named, (variant, entries_name(&[&check])), said);
            continue;
        };
        if runs.is_empty() {
            let keys = statuses.entry((variant, said)).or_default();
            if !keys.contains(&check) {
                keys.push(check);
            }
            continue;
        }
        let place = |run: &SweepRun| -> (String, String) {
            if run.field.is_empty() {
                (variant.clone(), run_name(run))
            } else {
                (variant.clone(), run.field.clone())
            }
        };
        let add_to = |found: &mut BTreeMap<_, Vec<String>>,
                      named: &mut BTreeMap<_, Vec<String>>,
                      run: &SweepRun,
                      words: String| {
            if run.field.is_empty() {
                add(named, place(run), words);
            } else {
                add(found, place(run), words);
            }
        };

        // Which runs failed: of the files that name each run's report by
        // its path, its own or the PDK's entry's, exactly those whose
        // reports aren't among the files that the entry built, whatever
        // failed action the build names; where every report built, none, as
        // the failure is the entry's own. Where no file names the reports'
        // paths: of one run, that run, where no report of the entry built; of
        // several, the runs together, never a field.
        let built_paths = built
            .get(&(variant.clone(), check.clone()))
            .unwrap_or(&none);
        if !paths {
            match runs.as_slice() {
                [run] if built_paths.is_empty() => add_to(&mut fields, &mut named, run, said),
                [_] => add(&mut named, (variant.clone(), entries_name(&[&check])), said),
                runs => {
                    let runs: Vec<&SweepRun> = runs.iter().collect();
                    add(&mut named, (variant.clone(), runs_name(&runs)), said);
                }
            }
            continue;
        }
        let failed: Vec<&SweepRun> = runs
            .iter()
            .filter(|run| !built_paths.iter().any(|path| is_report(path, &run.report)))
            .collect();
        if failed.is_empty() {
            add(&mut named, (variant.clone(), entries_name(&[&check])), said);
            continue;
        }

        // Each failed run's failure: the failed actions of the entry's
        // sign-off reports target that write its outputs, which tell its
        // own cause apart; else the entry's whole failure, as a failure that
        // two runs share, as their pool's planned answers', may name the
        // one's outputs alone, and a failed run always fails.
        let owner = keyed
            .keys
            .get(&(variant.clone(), check.clone()))
            .map(|found| crate::events::canonical(&found.reports))
            .unwrap_or_default();
        let told = causes
            .get(&(variant.clone(), check.clone()))
            .map_or(&[][..], Vec::as_slice);
        for run in failed {
            let own_words: Vec<String> = told
                .iter()
                .filter(|cause| {
                    cause.action.as_ref().is_some_and(|(label, output)| {
                        !owner.is_empty() && *label == owner && writes(output, &run.report)
                    })
                })
                .map(|cause| cause.words.clone())
                .collect();
            let words = if own_words.is_empty() {
                said.clone()
            } else {
                own_words.join("\n")
            };
            add_to(&mut fields, &mut named, run, words);
        }
    }
    for ((variant, said), keys) in statuses {
        let told = fields
            .iter()
            .chain(&named)
            .any(|((found, _), words)| *found == variant && words.contains(&said));
        if !told {
            let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
            add(&mut named, (variant, entries_name(&keys)), said);
        }
    }
    Placed {
        reports: placed,
        failures: joined(fields),
        named: joined(named),
    }
}

/// Each diagnostic of a variant's entry's own file, its file of its runs,
/// which can't be read or isn't the build's (`events::Read::diagnostics`),
/// in its `check_errors` by the entry (`entry of ...`), beside any failure
/// named so: never a run's failure, as its reports stand, placed by the
/// PDK's entry's names of their runs.
pub fn name_diagnostics(
    report: &mut SweepReport,
    diagnostics: &BTreeMap<(String, String), String>,
) {
    for ((name, check), words) in diagnostics {
        if let Some(variant) = report
            .variants
            .iter_mut()
            .find(|variant| variant.name == *name)
        {
            let found = variant
                .check_errors
                .entry(entries_name(&[check]))
                .or_default();
            if found.is_empty() {
                found.clone_from(words);
            } else if !found.contains(words.as_str()) {
                found.push('\n');
                found.push_str(words);
            }
        }
    }
}

/// Each failure that no field of a variant's record holds (`Placed::named`)
/// in its `check_errors`, by its name, which the table lists under "Check
/// errors".
pub fn name_failures(report: &mut SweepReport, named: &Failures) {
    for ((name, check), words) in named {
        if let Some(variant) = report
            .variants
            .iter_mut()
            .find(|variant| variant.name == *name)
        {
            variant.check_errors.insert(check.clone(), words.clone());
        }
    }
}

/// The fields of a variant's record that a key of the PDK's list names,
/// whose report holds the process and why it had nothing to measure
/// (`unchecked`): a key that no run answers, which the PDK lists as
/// unimplemented, holds by the block's spec, or doesn't list, carries its
/// status there, as before the entries were a key's (`carry_statuses`).
const CARRIED: [&str; 9] = [
    "electromigration",
    "voltages",
    "resistor_currents",
    "high_voltage_wells",
    "preferred_resistor_currents",
    "poly_currents",
    "narrow_poly",
    "hot_carriers",
    "diode_bias",
];

fn carried(key: &str) -> bool {
    CARRIED.contains(&key)
}

/// Why a key of `status` had nothing to measure on `pdk`, in the words of
/// its field's `unchecked`.
fn status_words(pdk: &str, found: &SweepKey) -> String {
    match found.status.as_str() {
        "unimplemented" if found.reason.is_empty() => format!("{pdk} lists it as unimplemented"),
        "unimplemented" => format!("{pdk} lists it as unimplemented: {}", found.reason),
        "spec_held" => format!("{pdk} holds it by the block's spec"),
        "unlisted" => format!("{pdk} doesn't list it"),
        other => format!("{pdk} gives it no run: {other}"),
    }
}

/// Each key of a variant that no run answers, carried into the record as
/// a status, never as a result: in the field that the key names, of those
/// that hold why a check had nothing to measure (`CARRIED`), its process and
/// why, which the table reads as no result, where no run of the variant's
/// fills that field, under any key, as the PDK's entry names every run, no
/// report or failure of the variant fills it and the variant didn't fail
/// whole. Without the PDK's entry nothing is carried, as no file then names
/// every run. A key that the variant's mode doesn't run (`not_run`), and one
/// of another field, carry nothing.
pub fn carry_statuses(report: &mut SweepReport, keyed: &Keyed, pdk: &str) {
    macro_rules! carry {
        ($variant:expr, $field:ident, $words:expr) => {
            if !$variant.$field.is_set() {
                let found = $variant.$field.get_or_insert_default();
                found.pdk = pdk.to_owned();
                found.unchecked = $words;
            }
        };
    }
    let Some(sweep) = keyed.pdk.as_ref() else {
        return;
    };
    let filled: Vec<&str> = sweep
        .keys
        .iter()
        .flat_map(|found| &found.runs)
        .chain(&sweep.others)
        .map(|run| run.field.as_str())
        .collect();
    for ((name, key), found) in &keyed.keys {
        if !found.runs.is_empty()
            || found.status == crate::events::RUN
            || found.status == "not_run"
            || !carried(key)
            || filled.contains(&key.as_str())
        {
            continue;
        }
        let Some(variant) = report
            .variants
            .iter_mut()
            .find(|variant| variant.name == *name)
        else {
            continue;
        };
        if !variant.error.is_empty() {
            continue;
        }
        let words = status_words(pdk, found);
        match key.as_str() {
            "electromigration" => carry!(variant, electromigration, words),
            "voltages" => carry!(variant, voltages, words),
            "resistor_currents" => carry!(variant, resistor_currents, words),
            "high_voltage_wells" => carry!(variant, high_voltage_wells, words),
            "preferred_resistor_currents" => carry!(variant, preferred_resistor_currents, words),
            "poly_currents" => carry!(variant, poly_currents, words),
            "narrow_poly" => carry!(variant, narrow_poly, words),
            "hot_carriers" => carry!(variant, hot_carriers, words),
            _ => carry!(variant, diode_bias, words),
        }
    }
}

/// The lines under the table that say that the sweep's entry of its PDK
/// failed to build, or none.
pub fn pdk_lines(report: &SweepReport) -> Vec<String> {
    if report.pdk_error.is_empty() {
        return Vec::new();
    }
    vec![
        String::new(),
        "PDK: the sweep's entry of its PDK failed to build, so a check that failed to build is \
         named by its entry, and `volts` holds the voltages to no figure of the block's for its \
         transients:"
            .to_owned(),
        format!("  {}", crate::render::last_line(&report.pdk_error)),
    ]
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
        "Estimates: the sweep's own declines and overrides of the PDK package's estimates failed to \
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
