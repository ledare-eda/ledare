//! The shortfalls of a check's report that a sweep counts (`reading
//! counts`; proposals/layout_in_rust.md, Decided 18), as the target's
//! `known_violations` keys them, nothing listed, an entry each that the
//! target would list to accept them all, of the checks whose tests this
//! program and the voltage test hold:
//!
//! ```text
//! reading counts --check=<key> --report=<path> --out=<path>
//!     [--figures=<path>]
//! ```
//!
//! - the electromigration check (`electromigration`), each net's layer of
//!   a wire or a cut over its limit, "vdd: m3", the sweep's `em` column;
//! - and those of its `volts` column, the checks that read the pool beside
//!   it: the voltages (`voltages`), by the node and the cause that put
//!   items over their figures, as `voltages_reading::entries` covers them,
//!   each held first to the block's own figure for its class's transients
//!   where `--figures` gives one, a file of a `BlockTransientFigures`, as
//!   the voltage test holds it, nothing taken of Ledare's estimates, which
//!   no other check reads; a resistor
//!   over its figure at a DC state (`resistor_currents`,
//!   `preferred_resistor_currents`); a net whose wells the marker doesn't
//!   cover (`high_voltage_wells`); a net whose poly is over its figure
//!   (`poly_currents`, `narrow_poly`); a MOSFET's finding over its figure
//!   (`hot_carriers`); and a diode forward-biased beyond its junction's
//!   figure (`diode_bias`);
//! - of its `symmetry` column, each parasitic rule of a matched group that
//!   the check measured (`layout_reading::measured_rules`) and that falls
//!   short, "M1/M2: same coupling", and whether any that it measured
//!   compared two members (`Shortfalls.compared`);
//! - of its `matching` column, each rule that a group that the check
//!   measured falls short of (`matching_reading::shortfalls`), "M1/M2:
//!   dummies".
//!
//! The sign-off report's, which the answers' code judges, the answers
//! program counts (`answers_reading counts`), which this program doesn't
//! carry.
//!
//! The report a file of its own, by its path, of its known fields alone, as
//! Python's protobuf reads it, and the keys written to `--out` as a
//! `Shortfalls` (shortfalls.proto). What it raises, it raises in Python's
//! class and words, its traceback's last line.

use std::io::Write;
use std::path::Path;

use buffa::{DecodeOptions, Message};
use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use listing::Dict;
use matching_report_rust_proto::ledare::MatchingReport;
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use shortfalls_rust_proto::ledare::{BlockTransientFigures, Shortfalls};
use symmetry_report_rust_proto::ledare::SymmetryReport;
use tests_program::command::{Arguments, Option_, Program};
use tests_program::files::{Raised, bytes_of, words};
use voltages_report_rust_proto::ledare::VoltagesReport;

use crate::checks::DESCRIPTORS;

#[cfg(test)]
#[path = "counts_tests.rs"]
mod tests;

/// The mode's command, which reading.py has none of.
pub const COMMAND: &str = "counts";

/// The checks whose shortfalls the mode counts, by their keys.
pub const CHECKS: [&str; 11] = [
    "electromigration",
    "voltages",
    "resistor_currents",
    "preferred_resistor_currents",
    "high_voltage_wells",
    "poly_currents",
    "narrow_poly",
    "hot_carriers",
    "diode_bias",
    "symmetry",
    "matching",
];

/// The mode's parser, apart from reading.py's, whose commands and usage it
/// leaves as they are.
pub const COUNTS: Program = Program {
    commands: &[COMMAND],
    options,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::help(),
        Option_::stored("--check", true),
        Option_::stored("--report", true),
        Option_::stored("--out", true),
        Option_::stored("--figures", false),
    ]
}

/// A report of `bytes`, a `ledare.<name>`, of its known fields alone, as
/// Python's protobuf reads it; protobuf's DecodeError where it refuses
/// them.
fn decoded<M: Message + Default>(bytes: &[u8], name: &str) -> Result<M, Raised> {
    let undecoded = || {
        Raised::new(
            "google.protobuf.message.DecodeError",
            format!("Error parsing message with type 'ledare.{name}'"),
        )
    };
    let known = report_files::known_fields(DESCRIPTORS, &format!("ledare.{name}"), bytes)
        .map_err(|_| undecoded())?;
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&known)
        .map_err(|_| undecoded())
}

/// The block's own figures for its devices' transients of the file
/// `bytes`, a `BlockTransientFigures` of its known fields, by class.
pub fn figures_of(bytes: &[u8]) -> Result<Dict<voltages_reading::TransientFigure>, Raised> {
    let given: BlockTransientFigures = decoded(bytes, "BlockTransientFigures")?;
    let mut figures = Dict::new();
    for figure in &given.figures {
        figures.set(
            &figure.device_class,
            voltages_reading::TransientFigure {
                peak: figure.peak,
                duty: figure.duty,
                why: figure.why.clone(),
            },
        );
    }
    Ok(figures)
}

/// The voltages' entries: `report` held as the voltage test holds it,
/// nothing taken of Ledare's estimates, by the block's own figures for its
/// devices' transients, `figures`, by class; then the entries that cover
/// its items over their figures (`voltages_reading::entries`), each one's
/// key.
pub fn voltages(
    report: &VoltagesReport,
    figures: &Dict<voltages_reading::TransientFigure>,
) -> Result<Vec<String>, Raised> {
    let taken = listing::Taken::default();
    let mut held = report.clone();
    let mut events = Vec::new();
    voltages_reading::as_taken(&mut held, &taken, &mut events);
    voltages_reading::own_figures(&mut held, figures, &taken, &mut events).map_err(
        |voltages_reading::NoKind(kind)| Raised::new("KeyError", python_format::repr(&kind)),
    )?;
    let entries = voltages_reading::entries(&held).map_err(|raised| match raised {
        voltages_reading::Raised::Key(key) => Raised::new("KeyError", python_format::repr(&key)),
        voltages_reading::Raised::Value(said) => Raised::new("ValueError", said),
        voltages_reading::Raised::Overflow(said) => Raised::new("OverflowError", said),
        voltages_reading::Raised::ZeroDivision => {
            Raised::new("ZeroDivisionError", "float division by zero")
        }
    })?;
    Ok(entries.into_iter().map(|entry| entry.key).collect())
}

/// The symmetry report's measured rules that fall short, each by its
/// group and rule, and whether any that it measured compared two members.
pub fn symmetry(report: &SymmetryReport) -> Shortfalls {
    let mut found = Shortfalls::default();
    for group in &report.groups {
        for at in layout_reading::measured_rules(group) {
            let rule = &group.rules[at];
            found.compared |= rule.compared != 0;
            if !rule.shortfalls.is_empty() {
                found.keys.push(format!("{}: {}", group.group, rule.rule));
            }
        }
    }
    found
}

/// The matching report's rules that its measured groups fall short of,
/// each by its group and rule (`matching_reading::item`).
pub fn matching(report: &MatchingReport) -> Vec<String> {
    report
        .groups
        .iter()
        .filter(|group| group.unchecked.is_empty())
        .flat_map(|group| {
            matching_reading::shortfalls(group)
                .into_iter()
                .map(move |at| {
                    words(&matching_reading::item(
                        group.name.as_bytes(),
                        group.rules[at].rule.as_bytes(),
                    ))
                })
        })
        .collect()
}

/// What a sweep counts of `check`'s report of `bytes` (`keys`), of the
/// symmetry report its `compared` too.
pub fn counted(
    check: &str,
    bytes: &[u8],
    figures: &dyn Fn() -> Result<Dict<voltages_reading::TransientFigure>, Raised>,
) -> Result<Shortfalls, Raised> {
    if check == "symmetry" {
        let report: SymmetryReport = decoded(bytes, "SymmetryReport")?;
        return Ok(symmetry(&report));
    }
    Ok(Shortfalls {
        keys: keys(check, bytes, figures)?,
        ..Default::default()
    })
}

/// The keys of `check`'s report of `bytes`, of the block's own figures for
/// its devices' transients, `figures`, which only the voltages read, and
/// read only of them.
pub fn keys(
    check: &str,
    bytes: &[u8],
    figures: &dyn Fn() -> Result<Dict<voltages_reading::TransientFigure>, Raised>,
) -> Result<Vec<String>, Raised> {
    Ok(match check {
        "symmetry" => {
            let report: SymmetryReport = decoded(bytes, "SymmetryReport")?;
            symmetry(&report).keys
        }
        "matching" => {
            let report: MatchingReport = decoded(bytes, "MatchingReport")?;
            matching(&report)
        }
        "electromigration" => {
            let report: ElectromigrationReport = decoded(bytes, "ElectromigrationReport")?;
            report
                .nets
                .iter()
                .flat_map(|net| {
                    net.layers
                        .iter()
                        // Of a wire or a cut over its limit, as Python's truth
                        // of the list.
                        .filter(|layer| !layer.over.is_empty())
                        .map(|layer| format!("{}: {}", net.net, layer.layer))
                })
                .collect()
        }
        "voltages" => {
            let report: VoltagesReport = decoded(bytes, "VoltagesReport")?;
            voltages(&report, &figures()?)?
        }
        "resistor_currents" | "preferred_resistor_currents" => {
            let report: ResistorCurrentsReport = decoded(bytes, "ResistorCurrentsReport")?;
            report
                .resistors
                .iter()
                .filter(|finding| finding.over)
                .map(|finding| finding.item.clone())
                .collect()
        }
        "high_voltage_wells" => {
            let report: HighVoltageWellsReport = decoded(bytes, "HighVoltageWellsReport")?;
            report
                .wells
                .iter()
                .filter(|finding| finding.falls_short)
                .map(|finding| finding.item.clone())
                .collect()
        }
        "poly_currents" | "narrow_poly" => {
            let report: PolyCurrentsReport = decoded(bytes, "PolyCurrentsReport")?;
            report
                .nets
                .iter()
                .filter(|net| net.over)
                .map(|net| net.item.clone())
                .collect()
        }
        "hot_carriers" => {
            let report: HotCarriersReport = decoded(bytes, "HotCarriersReport")?;
            hot_carriers_reading::findings(&report)
                .into_iter()
                .map(|(at, which)| hot_carriers_reading::finding(&report.devices[at], which))
                .filter(|finding| finding.over)
                .map(|finding| finding.item.clone())
                .collect()
        }
        "diode_bias" => {
            let report: DiodeBiasReport = decoded(bytes, "DiodeBiasReport")?;
            report
                .findings
                .iter()
                .filter(|finding| finding.over)
                .map(|finding| finding.item.clone())
                .collect()
        }
        _ => {
            return Err(Raised::new(
                "ValueError",
                format!(
                    "--check={check}: not one of the checks whose shortfalls a sweep counts: {}",
                    CHECKS.join(", ")
                ),
            ));
        }
    })
}

/// The mode (`counts`): `--check`'s report at `--report` read, and its keys
/// written to `--out`. It prints nothing.
pub fn counts(args: &Arguments, _out: &mut dyn Write) -> Result<bool, Raised> {
    let report = Path::new(args.one("--report"));
    let bytes = bytes_of(report)?;
    let figured = args.one("--figures");
    let figures = || {
        if figured.is_empty() {
            return Ok(Dict::new());
        }
        figures_of(&bytes_of(Path::new(figured))?)
    };
    let written = counted(args.one("--check"), &bytes, &figures)?.encode_to_vec();
    let out = Path::new(args.one("--out"));
    std::fs::write(out, written)
        .map_err(|error| Raised::from(report_files::os_error(&error, out)))?;
    Ok(true)
}
