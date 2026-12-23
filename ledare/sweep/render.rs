// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table of a sweep's record, a `SweepReport`, as the in-process sweep's
//! `table` wrote it, to the byte, of every record that a sweep of Bazel targets
//! makes (`record::assemble`): each variant's row, its size, DRC, LVS,
//! `sym`, `match`, `em`, `signoff` and `volts`, which a sweep without
//! layout has the last two of alone, a `spec` column where no measurement's
//! is left, and each expectation's worst value before and after layout;
//! then the legend, the cap on the supplies, the mismatches and the stress
//! of Ledare's choosing that the reports rest on, the estimates of a
//! check's figures that the columns count against, the spec errors and the
//! check errors. The columns that count shortfalls count them as the tests'
//! programs do, run as processes on a file of the report, as the build runs
//! them (`reading counts`, `answers_reading counts`; decisions/specs.md, "A
//! sweep has two sign-off columns, ..."), so that the table program carries
//! no check's judge. A record of the in-process sweep's cells that no
//! target declares, which no sweep of Bazel targets records, is refused:
//! the in-process sweep, which went at proposals/done/bazel_sweeps.md's step 3,
//! rendered it.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::Message;
use python_format::{format_fixed, format_general, is_space, splitlines};
use reading::words;
use shortfalls_rust_proto::ledare::Shortfalls;
use spec_report_rust_proto::ledare::SpecReport;
use sweep_rust_proto::ledare::{SweepReport, VariantReport};

/// The test of a spec report's error that says that the report failed to
/// build (`record::record_failure`): no test's, so its every cell is the
/// error.
pub const UNBUILT: &str = "(its build)";

/// Why a table can't be written, in the words that the in-process sweep raised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// A check that reads the electromigration check's pool beside it, as the
/// table program's `--pool-check` gives it, `"<check>|[cells]"` (or the
/// legacy three-part `"<check>|<program>|[cells]"`): its key, which names its
/// field of the variant's record and its check in the tests' program's count,
/// and whether it reads the drawn cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolCheck {
    pub check: String,
    pub cells: bool,
}

impl PoolCheck {
    /// Parses a `--pool-check` argument (`"<check>|[cells]"` or legacy
    /// `"<check>|<program>|[cells]"`).
    pub fn parse(argument: &str) -> Result<PoolCheck, Error> {
        let parts: Vec<&str> = argument.split('|').collect();
        let (check, cells_part) = match parts.as_slice() {
            [check, cells] if !check.is_empty() && matches!(*cells, "" | "cells") => {
                (*check, *cells)
            }
            [check, program, cells]
                if !check.is_empty() && !program.is_empty() && matches!(*cells, "" | "cells") =>
            {
                (*check, *cells)
            }
            _ => {
                return Err(Error(format!(
                    "--pool-check={argument}: not <check>|[cells] or <check>|<program>|[cells]"
                )));
            }
        };
        Ok(PoolCheck {
            check: check.to_owned(),
            cells: cells_part == "cells",
        })
    }
}

/// The tests' programs that count a report's shortfalls, by their paths,
/// and the block's own figures for its devices' transients on the sweep's
/// process, a `BlockTransientFigures`'s bytes, which the voltages are held
/// to.
pub struct Counting {
    pub reading: PathBuf,
    pub answers: PathBuf,
    pub figures: Vec<u8>,
}

/// The name of signal `number`, or "signal <n>" where it has none, as
/// Python's `signal.Signals` names it.
fn signal_name(number: i32) -> String {
    let name = match number {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        7 => "SIGBUS",
        8 => "SIGFPE",
        9 => "SIGKILL",
        10 => "SIGUSR1",
        11 => "SIGSEGV",
        12 => "SIGUSR2",
        13 => "SIGPIPE",
        14 => "SIGALRM",
        15 => "SIGTERM",
        _ => return format!("signal {number}"),
    };
    name.to_owned()
}

/// What `program`, a tests' program, counts of `report`, `check`'s
/// bytes, as the in-process sweep's `counted` runs it: in a directory of its own,
/// which holds the report and, where `figures` is given, the block's own
/// figures, and names them, so that its command line is ASCII; its error,
/// the signal or the status that stopped it, where it fails.
pub fn counted(
    program: &Path,
    check: &str,
    report: &[u8],
    figures: Option<&[u8]>,
) -> Result<Shortfalls, Error> {
    let failed = |said: String| {
        Error(format!(
            "the shortfalls of {check}'s report couldn't be counted: {said}"
        ))
    };
    let directory = Scratch::new().map_err(|error| failed(format!("{error}")))?;
    let here = directory.path();
    let write = |name: &str, bytes: &[u8]| {
        std::fs::write(here.join(name), bytes).map_err(|error| failed(format!("{error}")))
    };
    write("report.binpb", report)?;
    let mut command = Command::new(program);
    command.args([
        "counts",
        &format!("--check={check}"),
        "--report=report.binpb",
        "--out=shortfalls.binpb",
    ]);
    if let Some(figures) = figures {
        write("figures.binpb", figures)?;
        command.arg("--figures=figures.binpb");
    }
    let done = command
        .current_dir(here)
        .output()
        .map_err(|error| failed(format!("the tests' program couldn't run: {error}")))?;
    let said = String::from_utf8_lossy(&done.stderr);
    let said = said.trim_matches(is_space);
    if !done.status.success() {
        use std::os::unix::process::ExitStatusExt;
        if let Some(number) = done.status.signal() {
            let stopped = format!("the tests' program was stopped by {}", signal_name(number));
            return Err(failed(if said.is_empty() {
                stopped
            } else {
                format!("{stopped}: {said}")
            }));
        }
        return Err(failed(if said.is_empty() {
            format!(
                "the tests' program exited with {}",
                done.status.code().unwrap_or(-1)
            )
        } else {
            said.to_owned()
        }));
    }
    let keys = here.join("shortfalls.binpb");
    let bytes = std::fs::read(&keys)
        .map_err(|_| failed("the tests' program exited with 0 and wrote no counts".to_owned()))?;
    build_decode::decode(&bytes).map_err(|error| failed(format!("{error}")))
}

/// A temporary directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Scratch> {
        let base = std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        for attempt in 0..1000u32 {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.subsec_nanos())
                .unwrap_or(0);
            let path = base.join(format!(
                "ledare_counts_{}_{nanos}_{attempt}",
                std::process::id()
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Scratch(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(std::io::Error::other(
            "no temporary directory could be made",
        ))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Python's `str.strip()`.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// The last of `text`'s lines, as Python's `(text.splitlines() or
/// [""])[-1]` gives it.
pub fn last_line(text: &str) -> &str {
    splitlines(text).last().copied().unwrap_or("")
}

/// The characters that Python's `str.isdigit` counts a digit, those whose
/// Unicode numeric type is decimal or digit, as ranges, of the Unicode
/// version of Ledare's Python, 3.12's 15.0.0: by `chr(c).isdigit()` of
/// every code point, joined into ranges, which a change of Python's version
/// regenerates.
const DIGITS: [(u32, u32); 83] = [
    (0x30, 0x39),
    (0xB2, 0xB3),
    (0xB9, 0xB9),
    (0x660, 0x669),
    (0x6F0, 0x6F9),
    (0x7C0, 0x7C9),
    (0x966, 0x96F),
    (0x9E6, 0x9EF),
    (0xA66, 0xA6F),
    (0xAE6, 0xAEF),
    (0xB66, 0xB6F),
    (0xBE6, 0xBEF),
    (0xC66, 0xC6F),
    (0xCE6, 0xCEF),
    (0xD66, 0xD6F),
    (0xDE6, 0xDEF),
    (0xE50, 0xE59),
    (0xED0, 0xED9),
    (0xF20, 0xF29),
    (0x1040, 0x1049),
    (0x1090, 0x1099),
    (0x1369, 0x1371),
    (0x17E0, 0x17E9),
    (0x1810, 0x1819),
    (0x1946, 0x194F),
    (0x19D0, 0x19DA),
    (0x1A80, 0x1A89),
    (0x1A90, 0x1A99),
    (0x1B50, 0x1B59),
    (0x1BB0, 0x1BB9),
    (0x1C40, 0x1C49),
    (0x1C50, 0x1C59),
    (0x2070, 0x2070),
    (0x2074, 0x2079),
    (0x2080, 0x2089),
    (0x2460, 0x2468),
    (0x2474, 0x247C),
    (0x2488, 0x2490),
    (0x24EA, 0x24EA),
    (0x24F5, 0x24FD),
    (0x24FF, 0x24FF),
    (0x2776, 0x277E),
    (0x2780, 0x2788),
    (0x278A, 0x2792),
    (0xA620, 0xA629),
    (0xA8D0, 0xA8D9),
    (0xA900, 0xA909),
    (0xA9D0, 0xA9D9),
    (0xA9F0, 0xA9F9),
    (0xAA50, 0xAA59),
    (0xABF0, 0xABF9),
    (0xFF10, 0xFF19),
    (0x104A0, 0x104A9),
    (0x10A40, 0x10A43),
    (0x10D30, 0x10D39),
    (0x10E60, 0x10E68),
    (0x11052, 0x1105A),
    (0x11066, 0x1106F),
    (0x110F0, 0x110F9),
    (0x11136, 0x1113F),
    (0x111D0, 0x111D9),
    (0x112F0, 0x112F9),
    (0x11450, 0x11459),
    (0x114D0, 0x114D9),
    (0x11650, 0x11659),
    (0x116C0, 0x116C9),
    (0x11730, 0x11739),
    (0x118E0, 0x118E9),
    (0x11950, 0x11959),
    (0x11C50, 0x11C59),
    (0x11D50, 0x11D59),
    (0x11DA0, 0x11DA9),
    (0x11F50, 0x11F59),
    (0x16A60, 0x16A69),
    (0x16AC0, 0x16AC9),
    (0x16B50, 0x16B59),
    (0x1D7CE, 0x1D7FF),
    (0x1E140, 0x1E149),
    (0x1E2F0, 0x1E2F9),
    (0x1E4F0, 0x1E4F9),
    (0x1E950, 0x1E959),
    (0x1F100, 0x1F10A),
    (0x1FBF0, 0x1FBF9),
];

/// Whether `c` is a digit as Python's `str.isdigit` counts one (`DIGITS`).
pub fn is_digit(c: char) -> bool {
    let code = u32::from(c);
    DIGITS
        .binary_search_by(|&(first, last)| {
            if last < code {
                std::cmp::Ordering::Less
            } else if first > code {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// A figure's `text` and its `unit`, as prefixes.py's `joined` joins them
/// with `space` "": no unit where it has none or is a number's, a space
/// before a unit that starts with a digit.
fn joined(text: String, unit: &str) -> String {
    if unit.is_empty() || unit == "1" {
        return text;
    }
    let space = if unit.chars().next().is_some_and(is_digit) {
        " "
    } else {
        ""
    };
    format!("{text}{space}{unit}")
}

/// `value` with its unit, to three significant digits, as the in-process sweep's
/// `quantity` writes it: of a quantity, with the prefix that the library
/// chooses (`prefixes.quantity_text`); else as recorded.
pub fn quantity(value: f64, unit: &str, of_quantity: bool) -> String {
    if of_quantity {
        let (shown, written) = quantity::with_prefix(value, unit);
        let text = if (1000.0..1e15).contains(&shown.abs()) {
            format_fixed(shown, 0)
        } else {
            format_general(shown, 3)
        };
        return joined(text, &written);
    }
    joined(format_general(value, 3), unit)
}

fn unbuilt(report: &SpecReport) -> bool {
    report.errors.iter().any(|error| error.test == UNBUILT)
}

/// Whether `error`'s label accounts for a missing summary of `label`: an
/// empty label is test-wide, an exact label matches itself, and an `each(...)`
/// template with `{}` matches any label with that prefix and suffix.
fn error_covers_label(error_label: &str, label: &str) -> bool {
    if error_label.is_empty() || error_label == label {
        return true;
    }
    if let Some((prefix, suffix)) = error_label.split_once("{}") {
        return label.starts_with(prefix)
            && label.ends_with(suffix)
            && label.len() >= prefix.len() + suffix.len();
    }
    false
}

/// An expectation's worst value in a spec report, "!" and the number of
/// failing conditions if it fails; "error" where its expectation, test, or the
/// report failed.
fn cell(report: &SpecReport, test: &str, label: &str) -> String {
    for summary in &report.expectations {
        if summary.test == test && summary.label == label {
            let worst = &*summary.worst;
            let text = quantity(worst.value, &worst.unit, worst.quantity);
            return if summary.passed {
                text
            } else {
                format!("{text}!{}", summary.failures)
            };
        }
    }
    if report.errors.iter().any(|error| {
        error.test == UNBUILT || (error.test == test && error_covers_label(&error.label, label))
    }) {
        return "error".to_owned();
    }
    "-".to_owned()
}

fn spec_status(variant: &VariantReport) -> String {
    let mut status = if unbuilt(&variant.schematic) {
        "error"
    } else {
        "-"
    }
    .to_owned();
    if variant.extracted.is_set() {
        status += " / ";
        status += if unbuilt(&variant.extracted) {
            "error"
        } else {
            "-"
        };
    }
    status
}

/// A pool check's report of a variant, by its field: whether the variant
/// has it, its `error`, its `unchecked`, and its bytes.
struct Pooled {
    set: bool,
    error: String,
    unchecked: String,
    bytes: Vec<u8>,
}

macro_rules! pooled {
    ($field:expr) => {
        Pooled {
            set: $field.is_set(),
            error: $field.error.clone(),
            unchecked: $field.unchecked.clone(),
            bytes: $field.encode_to_vec(),
        }
    };
}

fn pooled(variant: &VariantReport, check: &str) -> Result<Pooled, Error> {
    Ok(match check {
        "voltages" => pooled!(variant.voltages),
        "resistor_currents" => pooled!(variant.resistor_currents),
        "high_voltage_wells" => pooled!(variant.high_voltage_wells),
        "preferred_resistor_currents" => pooled!(variant.preferred_resistor_currents),
        "poly_currents" => pooled!(variant.poly_currents),
        "narrow_poly" => pooled!(variant.narrow_poly),
        "hot_carriers" => pooled!(variant.hot_carriers),
        "diode_bias" => pooled!(variant.diode_bias),
        other => {
            return Err(Error(format!(
                "Protocol message VariantReport has no non-repeated submessage field \"{other}\""
            )));
        }
    })
}

/// Whether the variant has the report of `field`, as `HasField` says.
fn has(variant: &VariantReport, field: &str) -> bool {
    match field {
        "schematic" => variant.schematic.is_set(),
        "extracted" => variant.extracted.is_set(),
        "drc" => variant.drc.is_set(),
        "lvs" => variant.lvs.is_set(),
        "symmetry" => variant.symmetry.is_set(),
        "matching" => variant.matching.is_set(),
        "electromigration" => variant.electromigration.is_set(),
        "signoff" => variant.signoff.is_set(),
        other => pooled(variant, other).is_ok_and(|found| found.set),
    }
}

struct Renderer<'a> {
    counting: &'a Counting,
    pool_checks: &'a [PoolCheck],
}

impl Renderer<'_> {
    fn symmetry(&self, variant: &VariantReport) -> Result<String, Error> {
        let report = &*variant.symmetry;
        let measured = counted(
            &self.counting.reading,
            "symmetry",
            &report.encode_to_vec(),
            None,
        )?;
        let unchecked = report
            .groups
            .iter()
            .filter(|group| group.not_checked.is_empty())
            .flat_map(|group| &group.rules)
            .filter(|rule| !rule.not_checked.is_empty())
            .count();
        if !report.symmetric && unchecked == 0 && !measured.compared {
            return Ok("-".to_owned());
        }
        let short = measured.keys.len();
        let mut parts = Vec::new();
        if !report.mismatches.is_empty() {
            parts.push(format!("{} off", report.mismatches.len()));
        }
        if short > 0 {
            parts.push(format!("{short} short"));
        }
        if unchecked > 0 {
            parts.push(format!("{unchecked} unchecked"));
        }
        Ok(if parts.is_empty() {
            "ok".to_owned()
        } else {
            parts.join(", ")
        })
    }

    fn matching(&self, variant: &VariantReport) -> Result<String, Error> {
        let report = &*variant.matching;
        if !report.error.is_empty() {
            return Ok("error".to_owned());
        }
        if report
            .groups
            .iter()
            .all(|group| !group.unchecked.is_empty())
        {
            return Ok("-".to_owned());
        }
        let count = counted(
            &self.counting.reading,
            "matching",
            &report.encode_to_vec(),
            None,
        )?
        .keys
        .len();
        Ok(if count > 0 {
            count.to_string()
        } else {
            "ok".to_owned()
        })
    }

    fn electromigration(&self, variant: &VariantReport) -> Result<String, Error> {
        let report = &*variant.electromigration;
        if !report.error.is_empty() {
            return Ok("error".to_owned());
        }
        if !report.unchecked.is_empty() {
            return Ok("-".to_owned());
        }
        let count = counted(
            &self.counting.reading,
            "electromigration",
            &report.encode_to_vec(),
            // No figures, as sweep.py gives the electromigration check's
            // count, in a file all the same.
            Some(&[]),
        )?
        .keys
        .len();
        Ok(if count > 0 {
            count.to_string()
        } else {
            "ok".to_owned()
        })
    }

    fn signoff(&self, variant: &VariantReport) -> Result<String, Error> {
        let report = &*variant.signoff;
        if !report.errors.is_empty() {
            return Ok("error".to_owned());
        }
        let count = counted(
            &self.counting.answers,
            "signoff",
            &report.encode_to_vec(),
            None,
        )?
        .keys
        .len();
        if count == 0 && report.checked.is_empty() {
            return Ok("-".to_owned());
        }
        Ok(if count > 0 {
            count.to_string()
        } else {
            "ok".to_owned()
        })
    }

    fn volts(&self, variant: &VariantReport) -> Result<String, Error> {
        let mut count = 0;
        let mut measured = false;
        for check in self.pool_checks {
            let found = pooled(variant, &check.check)?;
            if !found.set {
                continue;
            }
            if !found.error.is_empty() {
                return Ok("error".to_owned());
            }
            if !found.unchecked.is_empty() {
                continue;
            }
            measured = true;
            count += counted(
                &self.counting.reading,
                &check.check,
                &found.bytes,
                Some(&self.counting.figures),
            )?
            .keys
            .len();
        }
        if !measured {
            return Ok("-".to_owned());
        }
        Ok(if count > 0 {
            count.to_string()
        } else {
            "ok".to_owned()
        })
    }

    /// A check's column: "error" where its report failed to build, else
    /// what `shown` gives of its report, or "-" where the variant has none.
    fn shown(
        &self,
        variant: &VariantReport,
        field: &str,
        shown: impl FnOnce() -> Result<String, Error>,
    ) -> Result<String, Error> {
        if variant.check_errors.contains_key(field) {
            return Ok("error".to_owned());
        }
        if !has(variant, field) {
            return Ok("-".to_owned());
        }
        shown()
    }

    fn check_column(&self, field: &str) -> String {
        match field {
            "layout" => "size µm",
            "drc" => "DRC",
            "lvs" => "LVS",
            "symmetry" => "sym",
            "matching" => "match",
            "electromigration" => "em",
            "signoff" => "signoff",
            _ if self.pool_checks.iter().any(|check| check.check == field) => "volts",
            other => other,
        }
        .to_owned()
    }
}

/// Each element of `items` once, in the order that first names it, as
/// Python's `dict.fromkeys` keeps them.
fn once(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|item| seen.insert(item.clone()))
        .collect()
}

/// The table of `report`, as the in-process sweep's `table` wrote it, with
/// `pool_checks` counted in `volts`, of a sweep that draws its variants'
/// layouts where `layout`.
pub fn table(
    report: &SweepReport,
    pool_checks: &[PoolCheck],
    counting: &Counting,
    layout: bool,
) -> Result<String, Error> {
    if report
        .variants
        .iter()
        .any(|variant| !variant.undeclared.is_empty())
    {
        return Err(Error(
            "a record of cells that no target declares, which only the in-process sweep \
             recorded, whose table it wrote"
                .to_owned(),
        ));
    }
    let renderer = Renderer {
        counting,
        pool_checks,
    };
    let mut expectations: Vec<(String, String)> = Vec::new();
    for variant in &report.variants {
        for spec_report in [&*variant.schematic, &*variant.extracted] {
            for summary in &spec_report.expectations {
                let key = (summary.test.clone(), summary.label.clone());
                if !expectations.contains(&key) {
                    expectations.push(key);
                }
            }
        }
    }
    let listed: Vec<String> = report
        .variants
        .iter()
        .filter(|variant| !variant.undeclared_error.is_empty())
        .map(|variant| {
            format!(
                "  {}: couldn't be found: {}",
                variant.name,
                splitlines(&variant.undeclared_error)
                    .last()
                    .copied()
                    .unwrap_or("")
            )
        })
        .collect();
    let drawn: &[&str] = if layout {
        &["size µm", "DRC", "LVS", "sym", "match", "em"]
    } else {
        &[]
    };
    let mut header: Vec<String> = std::iter::once("variant")
        .chain(drawn.iter().copied())
        .chain(["signoff", "volts"])
        .map(str::to_owned)
        .collect();
    if !listed.is_empty() {
        header.push("undeclared".to_owned());
    }
    let statuses = expectations.is_empty()
        && report
            .variants
            .iter()
            .any(|variant| unbuilt(&variant.schematic) || unbuilt(&variant.extracted));
    if statuses {
        header.push("spec".to_owned());
    }
    header.extend(expectations.iter().map(|(_, label)| label.clone()));
    let (subset_marks, subsets) = postlayout_subset_footnotes(&report.variants);
    let mut rows = vec![header.clone()];
    for (variant_idx, variant) in report.variants.iter().enumerate() {
        if !variant.error.is_empty() {
            rows.push(vec![
                variant.name.clone(),
                format!(
                    "error: {}",
                    splitlines(&variant.error).last().copied().unwrap_or("")
                ),
            ]);
            continue;
        }
        let mut row = vec![variant.name.clone()];
        if layout {
            let sized = variant.width_um != 0.0 || variant.height_um != 0.0;
            row.push(if variant.check_errors.contains_key("layout") {
                "error".to_owned()
            } else if sized {
                format!(
                    "{}x{}",
                    format_fixed(variant.width_um, 1),
                    format_fixed(variant.height_um, 1)
                )
            } else {
                "-".to_owned()
            });
            row.push(renderer.shown(variant, "drc", || Ok(variant.drc.violations.to_string()))?);
            row.push(renderer.shown(variant, "lvs", || {
                Ok(
                    if variant.lvs.netlists_match && variant.lvs.properties_match {
                        "ok"
                    } else {
                        "FAIL"
                    }
                    .to_owned(),
                )
            })?);
            row.push(renderer.shown(variant, "symmetry", || renderer.symmetry(variant))?);
            row.push(renderer.shown(variant, "matching", || renderer.matching(variant))?);
            row.push(renderer.shown(variant, "electromigration", || {
                renderer.electromigration(variant)
            })?);
        }
        row.push(renderer.shown(variant, "signoff", || renderer.signoff(variant))?);
        row.push(
            if pool_checks
                .iter()
                .any(|check| variant.check_errors.contains_key(&check.check))
            {
                "error".to_owned()
            } else {
                renderer.volts(variant)?
            },
        );
        if !listed.is_empty() {
            row.push(
                if variant.undeclared_error.is_empty() {
                    "-"
                } else {
                    "error"
                }
                .to_owned(),
            );
        }
        if statuses {
            row.push(spec_status(variant));
        }
        for (test, label) in &expectations {
            let mut found = cell(&variant.schematic, test, label);
            if variant.extracted.is_set() {
                found += " / ";
                let post = cell(&variant.extracted, test, label);
                found += &post;
                if post != "-"
                    && post != "error"
                    && let Some(mark) = subset_marks.get(&(variant_idx, test.clone()))
                {
                    found += mark;
                }
            }
            row.push(found);
        }
        rows.push(row);
    }
    // A variant's error, the last cell of a shorter row, runs on past the
    // columns rather than widen the size's.
    let length = |text: &str| text.chars().count();
    let widths: Vec<usize> = (0..header.len())
        .map(|i| {
            rows.iter()
                .filter(|row| i < row.len() && (row.len() == header.len() || i < row.len() - 1))
                .map(|row| length(&row[i]))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut lines: Vec<String> = rows
        .iter()
        .map(|row| {
            let cells: Vec<String> = row
                .iter()
                .enumerate()
                .map(|(i, cell)| match widths.get(i) {
                    Some(&width) => {
                        let pad = width.saturating_sub(length(cell));
                        format!("{cell}{}", " ".repeat(pad))
                    }
                    None => cell.clone(),
                })
                .collect();
            cells.join("  ").trim_end_matches(is_space).to_owned()
        })
        .collect();
    // Whether a column is of an expectation held at groups of its test's
    // conditions, a reduction over them, whose failures are of groups.
    let grouped = report.variants.iter().any(|variant| {
        [&*variant.schematic, &*variant.extracted]
            .into_iter()
            .any(|found| {
                found.expectations.iter().any(|summary| {
                    summary.worst.group.is_set()
                        && expectations
                            .iter()
                            .any(|(test, label)| *test == summary.test && *label == summary.label)
                })
            })
    });
    let mut legend = format!(
        "Worst value over {}: {}; of a statistic of Monte Carlo samples, its \
         one-sided confidence bound, which its limit is checked against. '!n': fails at n \
         conditions.",
        if subsets.is_empty() {
            "the spec's conditions"
        } else {
            "checked conditions"
        },
        if layout {
            "schematic / post-layout"
        } else {
            "schematic, as no layout is drawn"
        }
    );
    if grouped {
        legend.push_str(
            " Of an expectation that reduces over its test's conditions, its worst group's \
             value, and '!n': fails at n groups.",
        );
    }
    // How much of its extracted wiring each variant simulated, where the
    // sweep's `pex` states a reduction.
    let mut reduced = false;
    let wiring: Vec<String> = report
        .variants
        .iter()
        .filter_map(|variant| {
            variant.extracted.pex.as_option()?;
            let wiring = words::reduced_wiring(&variant.extracted);
            reduced |= wiring.is_some();
            Some(match wiring {
                Some(wiring) => format!("{} has its {wiring}", variant.name),
                None => format!("{} has its full extraction", variant.name),
            })
        })
        .collect();
    let wiring = (!wiring.is_empty()).then(|| {
        if !reduced {
            return "The post-layout values are of each variant's full extraction: the sweep's \
                    `pex` found no smaller wiring worth using."
                .to_owned();
        }
        format!(
            "The sweep's `pex` makes post-layout values approximations where it reduces the \
             extracted wiring: {}. Confirm a variant in a sweep that states none, whose simulations \
             have the full extraction.",
            wiring.join(", ")
        )
    });
    // Each combination of extractions below the swept block that a variant's
    // simulations have, once, with its variants where they differ: the block
    // that a variant's parameters make of a child is the sweep's own, which
    // isn't drawn. A variant whose check didn't build simulated nothing.
    let mut extractions: Vec<(Option<String>, Vec<&str>)> = Vec::new();
    for variant in &report.variants {
        if !variant.schematic.is_set() || unbuilt(&variant.schematic) {
            continue;
        }
        let said = words::describe_extractions(&variant.schematic);
        match extractions.iter_mut().find(|(found, _)| *found == said) {
            Some((_, names)) => names.push(&variant.name),
            None => extractions.push((said, vec![&variant.name])),
        }
    }
    let differ = extractions.len() > 1;
    let extractions = extractions.into_iter().filter_map(|(said, names)| {
        let said = match said {
            None if !differ => return None,
            None => "Simulated with no extracted wiring".to_owned(),
            Some(said) => said,
        };
        Some(if differ {
            format!("{}: {said}.", names.join(", "))
        } else {
            format!("{said}.")
        })
    });
    let fault = |fault: words::Fault| Error(format!("{fault:?}"));
    // Each variant's cap, of its checks before and after layout merged, so
    // that a test that only the check after layout runs, as it needs the
    // drawn layout, is said with the others.
    let mut capped = Vec::new();
    for variant in &report.variants {
        let checks = [(*variant.schematic).clone(), (*variant.extracted).clone()];
        capped.extend(words::describe_supply_caps(&checks).map_err(fault)?);
    }
    let capped = once(capped);
    let swept: HashSet<String> = report
        .declined_estimates
        .iter()
        .chain(report.estimate_overrides.keys())
        .cloned()
        .collect();
    let reasons = HashMap::new();
    let mut chosen = Vec::new();
    for variant in &report.variants {
        for spec_report in [&*variant.schematic, &*variant.extracted] {
            chosen.extend(words::describe_chosen(spec_report, &reasons, &swept));
        }
    }
    for variant in &report.variants {
        chosen.extend(words::describe_stressed(
            &variant.extracted,
            &reasons,
            &swept,
            false,
        ));
    }
    let chosen = once(chosen);
    let estimated = estimated_columns(report);
    let failed = once(report.variants.iter().flat_map(|variant| {
        [
            ("schematic", &*variant.schematic),
            ("post-layout", &*variant.extracted),
        ]
        .into_iter()
        .flat_map(move |(when, spec_report)| {
            spec_report.errors.iter().map(move |error| {
                format!(
                    "  {}, {when}: {}: {}",
                    variant.name,
                    reading::words::error_target(error),
                    last_line(&error.message)
                )
            })
        })
    }));
    let mut errors = Vec::new();
    if !failed.is_empty() {
        errors.extend(["".to_owned(), "Spec errors:".to_owned()]);
        errors.extend(failed);
    }
    let mut unbuilt_checks = Vec::new();
    for variant in report
        .variants
        .iter()
        .filter(|variant| variant.error.is_empty())
    {
        let mut fields: Vec<&String> = variant.check_errors.keys().collect();
        fields.sort();
        for field in fields {
            unbuilt_checks.push(format!(
                "  {}, {}: {}",
                variant.name,
                renderer.check_column(field),
                last_line(&variant.check_errors[field])
            ));
        }
    }
    if !unbuilt_checks.is_empty() {
        errors.extend(["".to_owned(), "Check errors:".to_owned()]);
        errors.extend(unbuilt_checks);
    }
    let mut instances = Vec::new();
    if !listed.is_empty() {
        instances.extend([
            String::new(),
            "Undeclared: cells that no target declares, which the block's children test would \
             fail for. To adopt a variant that places one, make it a target first: a child's \
             module at other parameters as a ledare_variant of the child, which the block names \
             in children, and another block's module that is no child by naming its target in \
             children (sweeps.md, \"Children\"):"
                .to_owned(),
        ]);
        instances.extend(listed);
    }
    lines.push(String::new());
    lines.push(legend);
    for found in wiring
        .into_iter()
        .chain(extractions)
        .chain(capped)
        .chain(chosen)
        .chain(subsets)
        .chain(estimated)
    {
        lines.push(String::new());
        lines.push(found);
    }
    // The tests that the checks before layout leave out, as they need the
    // drawn layout, each once, which are no spec errors: the checks after
    // layout judge them, or, of a sweep without layout, nothing does.
    let left = once(
        report
            .variants
            .iter()
            .flat_map(|variant| words::describe_left_to_layout(&variant.schematic))
            .map(|said| format!("  {said}")),
    );
    if !left.is_empty() {
        lines.extend([
            String::new(),
            if layout {
                "Unchecked before layout: the checks before layout read none of the layout, so \
                 they leave the tests that need the drawn layout to the checks after layout:"
            } else {
                "Unchecked: the checks before layout read none of the layout, and the sweep draws \
                 none, so nothing judges the tests that need the drawn layout:"
            }
            .to_owned(),
        ]);
        lines.extend(left);
    }
    lines.extend(errors);
    lines.extend(instances);
    Ok(lines.join("\n"))
}

/// Footnote mark from 1, matching `datasheet.py`'s `_mark`:
/// `"†"`, `"‡"`, `"§"`, `"¶"`, `"††"`, ...
fn subset_mark(number: usize) -> String {
    const MARKS: [char; 4] = ['†', '‡', '§', '¶'];
    let idx = number.saturating_sub(1);
    let mark = MARKS[idx % MARKS.len()];
    let count = idx / MARKS.len() + 1;
    mark.to_string().repeat(count)
}

/// Collects keyed post-layout subset footnotes across variants, mapping each
/// `(variant_index, test)` to its footnote mark(s) and returning formatted
/// footer lines (naming variants whenever not every extracted variant shares
/// a note).
fn postlayout_subset_footnotes(
    variants: &[VariantReport],
) -> (HashMap<(usize, String), String>, Vec<String>) {
    struct SubsetNote {
        mark: String,
        note: String,
        variants: Vec<String>,
        variant_indices: Vec<usize>,
    }

    let extracted_variants = variants
        .iter()
        .filter(|variant| variant.error.is_empty() && variant.extracted.is_set())
        .count();
    let mut notes: Vec<SubsetNote> = Vec::new();
    let mut cell_marks: HashMap<(usize, String), Vec<usize>> = HashMap::new();
    for (idx, variant) in variants.iter().enumerate() {
        if !variant.error.is_empty() || !variant.extracted.is_set() {
            continue;
        }
        for (subset, described) in variant
            .extracted
            .postlayout_subsets
            .iter()
            .zip(words::describe_postlayout_subsets(&variant.extracted))
        {
            let note_idx = match notes.iter().position(|entry| entry.note == described) {
                Some(existing) => existing,
                None => {
                    let number = notes.len() + 1;
                    notes.push(SubsetNote {
                        mark: subset_mark(number),
                        note: described,
                        variants: Vec::new(),
                        variant_indices: Vec::new(),
                    });
                    notes.len() - 1
                }
            };
            if !notes[note_idx].variant_indices.contains(&idx) {
                notes[note_idx].variant_indices.push(idx);
                if !notes[note_idx].variants.contains(&variant.name) {
                    notes[note_idx].variants.push(variant.name.clone());
                }
            }
            let marks = cell_marks.entry((idx, subset.test.clone())).or_default();
            if !marks.contains(&note_idx) {
                marks.push(note_idx);
            }
        }
    }
    let formatted_marks: HashMap<(usize, String), String> = cell_marks
        .into_iter()
        .map(|(key, indices)| {
            let joined: String = indices
                .into_iter()
                .map(|i| notes[i].mark.as_str())
                .collect();
            (key, joined)
        })
        .collect();
    let lines: Vec<String> = notes
        .into_iter()
        .map(|entry| {
            if entry.variant_indices.len() < extracted_variants {
                format!(
                    "{} ({}): {}",
                    entry.mark,
                    entry.variants.join(", "),
                    entry.note
                )
            } else {
                format!("{} {}", entry.mark, entry.note)
            }
        })
        .collect();
    (formatted_marks, lines)
}

/// What the variants' check columns rest on that the PDK doesn't publish,
/// a sentence each, once, as the in-process sweep's `estimated_columns` says it.
pub fn estimated_columns(report: &SweepReport) -> Vec<String> {
    struct Held {
        firmness: String,
        phrase: String,
        basis: String,
        source: String,
        missing: String,
        columns: Vec<&'static str>,
    }
    let mut found: Vec<(String, Held)> = Vec::new();
    for variant in &report.variants {
        let columns = [
            (
                "em",
                variant.electromigration.is_set(),
                variant.electromigration.estimated.as_slice(),
            ),
            (
                "match",
                variant.matching.is_set(),
                variant.matching.estimated.as_slice(),
            ),
            (
                "signoff",
                variant.signoff.is_set(),
                variant.signoff.estimated.as_slice(),
            ),
            (
                "volts",
                variant.voltages.is_set(),
                variant.voltages.estimated.as_slice(),
            ),
            (
                "volts",
                variant.hot_carriers.is_set(),
                variant.hot_carriers.estimated.as_slice(),
            ),
            (
                "volts",
                variant.diode_bias.is_set(),
                variant.diode_bias.estimated.as_slice(),
            ),
        ];
        for (column, set, estimated) in columns {
            if !set {
                continue;
            }
            for held in estimated {
                if held.held == 0 {
                    continue;
                }
                let at = match found.iter().position(|(name, _)| *name == held.estimate) {
                    Some(at) => at,
                    None => {
                        found.push((
                            held.estimate.clone(),
                            Held {
                                firmness: words::firmness_words(&held.firmness).to_owned(),
                                phrase: held.phrase.clone(),
                                basis: held.basis.clone(),
                                source: held.source.clone(),
                                missing: held.missing.clone(),
                                columns: Vec::new(),
                            },
                        ));
                        found.len() - 1
                    }
                };
                let columns = &mut found[at].1.columns;
                if !columns.contains(&column) {
                    columns.push(column);
                }
            }
        }
    }
    found
        .into_iter()
        .map(|(_, held)| {
            let named: Vec<String> = held
                .columns
                .iter()
                .map(|column| format!("`{column}`"))
                .collect();
            format!(
                "The {} column{} shortfalls against {} of the {} ({}: {}), as {}.",
                named.join(" and "),
                if held.columns.len() > 1 {
                    "s count"
                } else {
                    " counts"
                },
                held.firmness,
                held.phrase,
                held.basis,
                held.source,
                held.missing
            )
        })
        .collect()
}
