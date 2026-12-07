// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tests of a layout's checks that the program judges, each as
//! reading.py's `check_*` judged its report: read in the same order, its
//! errors raised where the Python raised them, of their Python class and
//! words (`Raised`), its report marked by its judge's crate, as the
//! crate marks a `&mut` report, then written as textproto to the test's
//! undeclared outputs, and what it says printed.

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use listing::{Dict, Entry};
use lvs_report_rust_proto::ledare::LvsReport;
use matching_report_rust_proto::ledare::MatchingReport;
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use symmetry_report_rust_proto::ledare::SymmetryReport;
use tests_program::command::Arguments;
use tests_program::files::{
    Raised, copyfile, listing_failure, print, print_problems, read_report, reader, runfile, taken,
    write_report,
};
use voltages_report_rust_proto::ledare::VoltagesReport;

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;

/// The descriptors of the reports that the program writes, of their files
/// and of those that they import, which it writes them by.
pub(crate) static DESCRIPTORS: &[u8] = include_bytes!(env!("READING_REPORT_DESCRIPTORS"));

/// `(entries, no_check)` for `check` from extracted `--listed` arguments
/// (`pool_reading.read`).
fn pool_read_from(listed: &[&str], check: &str) -> Result<(Dict<Entry>, String), Raised> {
    let mut read = reader();
    pool_reading::read(listed, check, &mut read).map_err(listing_failure)
}

/// `(entries, no_check)` for `check` from the `--listed` arguments
/// (`pool_reading.read`).
fn pool_read(args: &Arguments, check: &str) -> Result<(Dict<Entry>, String), Raised> {
    pool_read_from(&args.all("--listed"), check)
}

/// Inputs for judging one pool-check report through `judge_pool`.
pub struct PoolRequest<'a> {
    /// Check key (e.g. `"electromigration"`, `"preferred_resistor_currents"`).
    pub key: &'a str,
    /// Pool check kind (`"electromigration"`, `"voltages"`, `"resistor_currents"`,
    /// `"preferred_resistor_currents"`, `"high_voltage_wells"`, `"poly_currents"`,
    /// `"narrow_poly"`, `"hot_carriers"`, `"diode_bias"`).
    pub kind: &'a str,
    /// Report `.binpb` rlocation.
    pub report: &'a str,
    /// Block or variant Bazel label.
    pub block: &'a str,
    /// `--listed` arguments (`<check>|<rlocation>`).
    pub listed: &'a [&'a str],
    /// `--listed-child` arguments (`<target>|<check>|<rlocation>`, for electromigration).
    pub listed_child: &'a [&'a str],
    /// `--transient-figures` arguments (for voltages).
    pub transient_figures: &'a [&'a str],
    /// Output textproto filename under `outputs`.
    pub output_filename: &'a str,
    /// When true, an unanswered report without an opt-out is appended to
    /// `problems` as an implemented-check failure (`signoff_judge`). When false,
    /// today's per-check test behavior is preserved (`reading`).
    pub fail_unanswered: bool,
    /// When `Some(pdk)`, verifies `report.pdk == pdk` before judging
    /// (`signoff_judge`). `None` preserves today's per-check test behavior.
    pub expected_pdk: Option<&'a str>,
    /// Whether the report is of a target without a layout, of its circuit
    /// alone (`signoff_judge --circuit-only`), whose checks need no opt-out
    /// where nothing declares a DC state or an activity (`circuit_opt_out`).
    pub circuit_only: bool,
}

/// The opt-out that a check of a target without a layout reads, `no_check`,
/// its target's, or, where it lists none and nothing declares a DC state or
/// an activity, why it has nothing to read: the checks that read the pool
/// follow the electromigration check's opt-out, which a target with a layout
/// needs there, as that check holds the conductors that every layout has
/// (decisions/signoff.md, "The checks that read the electromigration
/// check's pool, ..."), and a target without a layout has none, so that its
/// spec's own reasons, or its want of a spec, say it (decisions/signoff.md,
/// "A target without a layout has a circuit-only sign-off, ..."). Not of a
/// report that the PDK answers unchecked (`unanswered`), whose failure, where
/// the target lists no opt-out, is the judge's (`fail_unanswered`).
fn circuit_opt_out(
    req: &PoolRequest<'_>,
    no_check: String,
    declared: &[String],
    no_operating_point: &str,
    no_activity: &str,
    unanswered: bool,
) -> String {
    if !req.circuit_only || unanswered || !no_check.is_empty() || !declared.is_empty() {
        return no_check;
    }
    let why = if no_operating_point.is_empty() && no_activity.is_empty() {
        "no spec, which would declare its DC states and activities".to_owned()
    } else {
        format!(
            "a spec that declares no DC state ({no_operating_point}) and no activity \
             ({no_activity})"
        )
    };
    format!("it has no layout, whose conductors the electromigration check holds, and {why}")
}

fn check_report_pdk(req: &PoolRequest<'_>, actual_pdk: &str) -> Result<(), Raised> {
    if let Some(expected) = req.expected_pdk
        && actual_pdk != expected
    {
        return Err(Raised::new(
            "ValueError",
            format!(
                "PDK mismatch: PdkList is for {expected}, but {} report {} is for {actual_pdk}",
                req.key, req.report
            ),
        ));
    }
    Ok(())
}

/// Structured verdict returned by `judge_pool`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolVerdict {
    /// Problems found by judging the report (empty on pass or accepted opt-out).
    pub problems: Vec<String>,
    /// Whether the report was unanswered (`report.unanswered`).
    pub unanswered: bool,
    /// The report's `unchecked` field after marking.
    pub unchecked: String,
    /// Set to `Some(reason)` when the target supplied a valid opt-out that was
    /// accepted (including inherited opt-outs on blocks with absent devices,
    /// where the family reader returns early without setting `report.unchecked`).
    pub opted_out: Option<String>,
}

/// Formats an unanswered-report failure message for an implemented check entry.
fn unanswered_problem(key: &str, unchecked: &str) -> String {
    if unchecked.is_empty() {
        format!("{key}: the PDK lists {key} with a tool, but its report was unanswered")
    } else {
        format!(
            "{key}: the PDK lists {key} with a tool, but its report was unanswered ({unchecked})"
        )
    }
}

/// The entries as the pool checks' crates take them, in their order.
fn known(entries: &Dict<Entry>) -> Vec<(String, pool_reading::Listed)> {
    entries
        .items
        .iter()
        .map(|(name, entry)| {
            (
                name.clone(),
                pool_reading::Listed {
                    why: entry.why.clone(),
                    at_most: entry.at_most,
                },
            )
        })
        .collect()
}

/// The LVS test (`check_lvs`): the report and netgen's, written to the
/// outputs, and LVS's words.
pub fn lvs(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    let report: LvsReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "LvsReport",
        |r: &LvsReport| r.cell.as_str(),
    )?;
    write_report(
        DESCRIPTORS,
        &report,
        "LvsReport",
        &outputs.join("lvs_report.txtpb"),
        out,
    )?;
    copyfile(
        &runfile(args.one("--netgen_report"))?,
        &outputs.join("lvs.report"),
    )?;
    let (lines, passed) = layout_reading::lvs_lines(&report);
    for line in lines {
        print(out, &line)?;
    }
    Ok(passed)
}

/// The ValueError of a crate's refusal, `said`.
fn value_error(said: String) -> Raised {
    Raised::new("ValueError", said)
}

/// The symmetry test (`check_symmetry`): the report that its action wrote,
/// by what the target lists for `symmetry` and `drops` (`symmetry_listing`),
/// and its opt-out of the drops; its parasitics, then its groups' parasitic
/// rules but the drops, then their drops, each one's marks made on the
/// report before the next is judged, and before what it refuses is raised,
/// as reading.py's `_judged` makes them.
pub fn symmetry(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    use layout_reading::{DROPS_CHECK as DROPS, SYMMETRY};
    let mut report: SymmetryReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "SymmetryReport",
        |r: &SymmetryReport| r.cell.as_str(),
    )?;
    let listed = args.all("--listed");
    let mut read = reader();
    let (entries, unchecked) =
        listing::listed(&listed, &[SYMMETRY, DROPS], &mut read).map_err(listing_failure)?;
    if unchecked.get(SYMMETRY).is_some() {
        return Err(Raised::new(
            "ValueError",
            format!("--listed names {SYMMETRY} unchecked"),
        ));
    }
    let pairs = |check: &str| -> Vec<(String, String)> {
        entries
            .get(check)
            .expect("a check that the test reads")
            .items
            .iter()
            .map(|(item, entry)| (item.clone(), entry.why.clone()))
            .collect()
    };
    let listing =
        layout_reading::listing_of(&pairs(SYMMETRY), &pairs(DROPS)).map_err(value_error)?;
    let no_drops = unchecked.get(DROPS).cloned().unwrap_or_default();
    let mut marks = Vec::new();
    let mut problems = layout_reading::parasitic_problems(&report, &listing.parasitics, &mut marks);
    layout_reading::apply(&mut report, &marks);
    marks.clear();
    let found = layout_reading::rule_problems(&report, &listing.rules, &mut marks);
    layout_reading::apply(&mut report, &marks);
    problems.extend(found);
    marks.clear();
    let found = layout_reading::drops_problems(&report, &listing.drops, &no_drops, &mut marks);
    layout_reading::apply(&mut report, &marks);
    problems.extend(found);
    write_report(
        DESCRIPTORS,
        &report,
        "SymmetryReport",
        &outputs.join("symmetry_report.txtpb"),
        out,
    )?;
    let summary = layout_reading::summary(&report)
        .map_err(|_| Raised::new("ZeroDivisionError", "float division by zero"))?;
    print(out, &summary)?;
    print_problems(out, "The symmetry check fails:", &problems)?;
    Ok(problems.is_empty())
}

/// What the matching crate refused, as the Python raised it.
fn matching_raised(raised: matching_reading::Raised) -> Raised {
    let (class, said) = raised.python();
    Raised::new(class, said)
}

/// The matching test (`check_matching`): the report that its action wrote,
/// as the target takes Ledare's estimates, by the shortfalls that it lists
/// for `matching`; of a report of an error, which names nothing that it
/// lists, neither read.
pub fn matching(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    use matching_reading as matching;
    let mut report: MatchingReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "MatchingReport",
        |r: &MatchingReport| r.cell.as_str(),
    )?;
    let mut problems: Vec<String> = Vec::new();
    if report.error.is_empty() {
        let mut taken = taken(args, &report.pdk.clone())?;
        let owns: HashSet<String> = args
            .all("--owns-estimate")
            .into_iter()
            .map(str::to_owned)
            .collect();
        if !owns.is_empty() {
            taken = taken.of(&owns);
        }
        let (taking, groups) = matching::as_taken(&report, &taken);
        matching::apply_taking(&mut report, &groups).map_err(matching_raised)?;
        problems = taking;
        let (entries, _) = pool_read(args, matching::CHECK)?;
        let entries: Vec<(String, String)> = entries
            .items
            .iter()
            .map(|(item, entry)| (item.clone(), entry.why.clone()))
            .collect();
        let known = matching::rules_of(&entries).map_err(value_error)?;
        let marked = matching::mark_known(&report, &known);
        matching::apply_known(&mut report, &marked).map_err(matching_raised)?;
    }
    write_report(
        DESCRIPTORS,
        &report,
        "MatchingReport",
        &outputs.join("matching_report.txtpb"),
        out,
    )?;
    print(out, &matching::summary(&report))?;
    problems.extend(matching::problems(&report));
    print_problems(out, "The matching check fails:", &problems)?;
    Ok(problems.is_empty())
}

/// What the electromigration crate stopped with, as the Python raised it.
fn electromigration_raised(refusal: electromigration_reading::Refusal) -> Raised {
    match refusal {
        electromigration_reading::Refusal::DivisionByZero => Raised::new(
            "ZeroDivisionError",
            electromigration_reading::DIVISION_BY_ZERO,
        ),
    }
}

/// The electromigration check's entries by net and layer, as report.py's
/// `wires_of` reads them: the ValueError of the first that isn't one.
fn wires_of(
    entries: &Dict<Entry>,
) -> Result<
    Vec<(
        electromigration_reading::Wire,
        electromigration_reading::Known,
    )>,
    Raised,
> {
    let given: Vec<electromigration_reading::Entry> = entries
        .items
        .iter()
        .map(|(name, entry)| (name.clone(), entry.why.clone(), entry.at_most))
        .collect();
    electromigration_reading::wires_of(&given).map_err(|said| Raised::new("ValueError", said))
}

/// Builds a `PoolVerdict` from a pool check's marked report and problems,
/// optionally failing on an unanswered report (`req.fail_unanswered`) and
/// carrying accepted opt-outs explicitly even when the block has absent devices.
#[allow(clippy::too_many_arguments)]
fn finish_pool(
    req: &PoolRequest<'_>,
    mut problems: Vec<String>,
    no_check: &str,
    declared_empty: bool,
    unanswered: bool,
    unchecked: String,
    heading: &str,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    if req.fail_unanswered && unanswered && no_check.is_empty() {
        problems.push(unanswered_problem(req.key, &unchecked));
    }
    print_problems(out, heading, &problems)?;
    let opted_out = (!no_check.is_empty() && problems.is_empty() && declared_empty)
        .then(|| no_check.to_owned());
    Ok(PoolVerdict {
        problems,
        unanswered,
        unchecked,
        opted_out,
    })
}

/// Judges any of the 9 pool-check families (`electromigration`, `voltages`,
/// `resistor_currents`, `preferred_resistor_currents`, `high_voltage_wells`,
/// `poly_currents`, `narrow_poly`, `hot_carriers`, `diode_bias`), writing the
/// marked textproto report, printing its summary and failure diagnostics to
/// `out`, and returning a structured `PoolVerdict`.
///
/// Both today's `reading` subcommands (`fail_unanswered = false`) and
/// `signoff_judge` (`fail_unanswered = true`) call this function.
pub fn judge_pool(
    req: &PoolRequest<'_>,
    resolve_taken: impl FnOnce(&str, &[&str]) -> Result<listing::Taken, Raised>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    match req.kind {
        "electromigration" => judge_electromigration(req, resolve_taken, outputs, out),
        "poly_currents" | "narrow_poly" => judge_poly_currents(req, resolve_taken, outputs, out),
        "hot_carriers" => judge_hot_carriers(req, resolve_taken, outputs, out),
        "voltages" => judge_voltages(req, resolve_taken, outputs, out),
        "resistor_currents" | "preferred_resistor_currents" => {
            judge_resistor_currents(req, outputs, out)
        }
        "high_voltage_wells" => judge_high_voltage_wells(req, outputs, out),
        "diode_bias" => judge_diode_bias(req, resolve_taken, outputs, out),
        other => Err(Raised::new(
            "ValueError",
            format!("{}: unknown pool check kind {other:?}", req.key),
        )),
    }
}

fn judge_electromigration(
    req: &PoolRequest<'_>,
    resolve_taken: impl FnOnce(&str, &[&str]) -> Result<listing::Taken, Raised>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    use electromigration_reading as em;
    let mut report: ElectromigrationReport = read_report(
        DESCRIPTORS,
        req.report,
        "ElectromigrationReport",
        |r: &ElectromigrationReport| r.cell.as_str(),
    )?;
    check_report_pdk(req, &report.pdk)?;
    let estimated: Vec<&str> = report
        .estimated
        .iter()
        .map(|e| e.estimate.as_str())
        .collect();
    let taken = resolve_taken(&report.pdk, &estimated)?;
    let mut events = Vec::new();
    let mut problems =
        em::as_taken(&mut report, &taken, &mut events).map_err(electromigration_raised)?;
    let (entries, no_check) = pool_read_from(req.listed, req.key)?;
    let wires = wires_of(&entries)?;
    // What each child's own target lists (`known_children`), of those that
    // list any.
    let mut read = reader();
    let (by_target, _) = listing::listed_children(req.listed_child, &[req.key], &mut read)
        .map_err(listing_failure)?;
    let mut children: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (target, checks) in &by_target.items {
        let listed = checks.get(req.key).expect("the check that the test reads");
        let wires = wires_of(listed)?;
        if !wires.is_empty() {
            children.push((
                target.clone(),
                wires.into_iter().map(|(key, _)| key).collect(),
            ));
        }
    }
    problems.extend(em::judge(
        &mut report,
        req.block,
        &no_check,
        &wires,
        &children,
        &mut events,
    ));
    write_report(
        DESCRIPTORS,
        &report,
        "ElectromigrationReport",
        &outputs.join(req.output_filename),
        out,
    )?;
    print(out, &em::summary(&report))?;
    finish_pool(
        req,
        problems,
        &no_check,
        report.declared.is_empty(),
        false,
        report.unchecked,
        "The electromigration check fails:",
        out,
    )
}

/// Runs one of `reading`'s pool-check commands through `judge_pool`.
fn run_pool_command(
    args: &Arguments,
    check: &str,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<bool, Raised> {
    let listed = args.all("--listed");
    let listed_child = if check == electromigration_reading::CHECK {
        args.all("--listed-child")
    } else {
        Vec::new()
    };
    let transient_figures = if check == voltages_reading::CHECK {
        args.all("--transient-figures")
    } else {
        Vec::new()
    };
    let filename = format!("{check}_report.txtpb");
    let req = PoolRequest {
        key: check,
        kind: check,
        report: args.one("--report"),
        block: args.one("--block"),
        listed: &listed,
        listed_child: &listed_child,
        transient_figures: &transient_figures,
        output_filename: &filename,
        fail_unanswered: false,
        expected_pdk: None,
        circuit_only: false,
    };
    let verdict = judge_pool(&req, |pdk, _| taken(args, pdk), outputs, out)?;
    Ok(verdict.problems.is_empty())
}

/// The electromigration test (`check_electromigration`): what the target
/// takes of Ledare's estimates, its opt-out and the shortfalls that it and
/// its children list.
pub fn electromigration(
    args: &Arguments,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<bool, Raised> {
    run_pool_command(args, electromigration_reading::CHECK, outputs, out)
}

/// What the poly checks' crate raised, as the Python raised it.
fn poly_raised(raised: poly_currents_reading::Raised) -> Raised {
    match raised {
        poly_currents_reading::Raised::Key(key) => {
            Raised::new("KeyError", ledare_literals::quoted(&key))
        }
        other => {
            let (class, said) = other.python();
            Raised::new(class, said)
        }
    }
}

fn judge_poly_currents(
    req: &PoolRequest<'_>,
    resolve_taken: impl FnOnce(&str, &[&str]) -> Result<listing::Taken, Raised>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    use poly_currents_reading as poly;
    let mut report: PolyCurrentsReport = read_report(
        DESCRIPTORS,
        req.report,
        "PolyCurrentsReport",
        |r: &PolyCurrentsReport| r.cell.as_str(),
    )?;
    check_report_pdk(req, &report.pdk)?;
    let estimated: Vec<&str> = report
        .estimated
        .iter()
        .map(|e| e.estimate.as_str())
        .collect();
    let taken = resolve_taken(&report.pdk, &estimated)?;
    let (entries, no_check) = pool_read_from(req.listed, req.key)?;
    let no_check = circuit_opt_out(
        req,
        no_check,
        &report.declared,
        &report.no_operating_point,
        &report.no_activity,
        report.unanswered,
    );
    let mut events = Vec::new();
    let problems = poly::judge(
        &mut report,
        req.block,
        &no_check,
        &known(&entries),
        req.kind,
        &taken,
        &mut events,
    )
    .map_err(poly_raised)?;
    write_report(
        DESCRIPTORS,
        &report,
        "PolyCurrentsReport",
        &outputs.join(req.output_filename),
        out,
    )?;
    let summary = poly::summary(&report, req.kind).map_err(poly_raised)?;
    print(out, &summary)?;
    let name = poly::name(req.kind).expect("a poly check's name");
    finish_pool(
        req,
        problems,
        &no_check,
        report.declared.is_empty(),
        report.unanswered,
        report.unchecked,
        &format!("The {name} check fails:"),
        out,
    )
}

/// The poly current test, or its guideline's, narrow poly, by the
/// command's name (`check_poly_currents`).
pub fn poly_currents(
    args: &Arguments,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<bool, Raised> {
    run_pool_command(args, args.command.as_str(), outputs, out)
}

fn judge_hot_carriers(
    req: &PoolRequest<'_>,
    resolve_taken: impl FnOnce(&str, &[&str]) -> Result<listing::Taken, Raised>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    use hot_carriers_reading as hot;
    let mut report: HotCarriersReport = read_report(
        DESCRIPTORS,
        req.report,
        "HotCarriersReport",
        |r: &HotCarriersReport| r.cell.as_str(),
    )?;
    check_report_pdk(req, &report.pdk)?;
    let (entries, no_check) = pool_read_from(req.listed, req.key)?;
    let no_check = circuit_opt_out(
        req,
        no_check,
        &report.declared,
        &report.no_operating_point,
        &report.no_activity,
        report.unanswered,
    );
    let known = known(&entries);
    let estimated: Vec<&str> = report
        .estimated
        .iter()
        .map(|e| e.estimate.as_str())
        .collect();
    let taken = resolve_taken(&report.pdk, &estimated)?;
    let mut events = Vec::new();
    let problems = hot::judge(
        &mut report,
        req.block,
        &no_check,
        &known,
        &taken,
        &mut events,
    )
    .map_err(|_| Raised::new("ZeroDivisionError", hot::DIVISION_BY_ZERO))?;
    write_report(
        DESCRIPTORS,
        &report,
        "HotCarriersReport",
        &outputs.join(req.output_filename),
        out,
    )?;
    print(out, &hot::summary(&report))?;
    let had_check_problems = !problems.is_empty();
    let verdict = finish_pool(
        req,
        problems,
        &no_check,
        report.declared.is_empty(),
        report.unanswered,
        report.unchecked.clone(),
        &format!("The {} check fails:", hot::NAME),
        out,
    )?;
    if had_check_problems {
        let target = req
            .block
            .rsplit_once(':')
            .map_or(req.block, |(_, after)| after);
        let listed = hot::to_list(&report, &known, target).map_err(|raised| {
            let (class, said) = raised.python();
            Raised::new(class, said)
        })?;
        if !listed.is_empty() {
            print(out, &format!("\n{listed}"))?;
        }
    }
    Ok(verdict)
}

/// The hot carrier test (`check_hot_carriers`): the report by the target's
/// opt-out, what it takes of Ledare's estimates and the shortfalls that it
/// lists, and what it would list where it fails.
pub fn hot_carriers(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    run_pool_command(args, hot_carriers_reading::CHECK, outputs, out)
}

/// What a judge's crate refused, as the Python raised it, of its class and
/// its words (every judge crate's `Raised::python`).
fn python_raised((class, said): (&'static str, String)) -> Raised {
    Raised::new(class, said)
}

fn judge_voltages(
    req: &PoolRequest<'_>,
    resolve_taken: impl FnOnce(&str, &[&str]) -> Result<listing::Taken, Raised>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    use voltages_reading as volts;
    let measured: VoltagesReport = read_report(
        DESCRIPTORS,
        req.report,
        "VoltagesReport",
        |r: &VoltagesReport| r.cell.as_str(),
    )?;
    check_report_pdk(req, &measured.pdk)?;
    let (entries, no_check) = pool_read_from(req.listed, req.key)?;
    let no_check = circuit_opt_out(
        req,
        no_check,
        &measured.declared,
        &measured.no_operating_point,
        &measured.no_activity,
        measured.unanswered,
    );
    let estimated: Vec<&str> = measured
        .estimated
        .iter()
        .map(|e| e.estimate.as_str())
        .collect();
    let taken = resolve_taken(&measured.pdk, &estimated)?;
    let mut read = reader();
    let figures =
        listing::transient_figures(req.transient_figures, &mut read).map_err(listing_failure)?;
    let mut own: Dict<volts::TransientFigure> = Dict::new();
    for (class, figure) in &figures.items {
        own.set(
            class,
            volts::TransientFigure {
                peak: figure.peak,
                duty: figure.duty,
                why: figure.why.clone(),
            },
        );
    }
    // A copy of the report that the action wrote, as `hold` holds it.
    let held = volts::hold(&measured, &taken, &own);
    let mut report = measured.clone();
    volts::apply_held(&mut report, &held.events);
    if let Some(kind) = held.refused {
        return Err(python_raised(volts::Raised::Key(kind).python()));
    }
    // Its problems, `Held.problems`: each issue's words once, in order,
    // then its own figures'.
    let mut problems: Vec<String> = Vec::new();
    for issue in &held.issues {
        if !problems.contains(&issue.message) {
            problems.push(issue.message.clone());
        }
    }
    problems.extend(held.figure_problems.iter().cloned());
    let known = known(&entries);
    let mut marks = Vec::new();
    problems.extend(
        volts::judge(&mut report, req.block, &no_check, &known, &mut marks)
            .map_err(|raised| python_raised(raised.python()))?,
    );
    write_report(
        DESCRIPTORS,
        &report,
        "VoltagesReport",
        &outputs.join(req.output_filename),
        out,
    )?;
    print(out, &volts::summary(&report))?;
    let had_check_problems = !problems.is_empty();
    let verdict = finish_pool(
        req,
        problems,
        &no_check,
        report.declared.is_empty(),
        report.unanswered,
        report.unchecked.clone(),
        "The voltage check fails:",
        out,
    )?;
    if had_check_problems {
        let target = req
            .block
            .rsplit_once(':')
            .map_or(req.block, |(_, after)| after);
        let listed = volts::to_list(&report, &known, &taken, target)
            .map_err(|raised| python_raised(raised.python()))?;
        if !listed.is_empty() {
            print(out, &format!("\n{listed}"))?;
        }
    }
    Ok(verdict)
}

/// The voltage test (`check_voltages`): the report as its target holds it
/// (`voltages_reading.hold`), by what it takes of Ledare's estimates and its
/// own figures for its devices' transients on the report's PDK, then judged
/// by its opt-out and the shortfalls that it lists; and what it would list,
/// where it fails.
pub fn voltages(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    run_pool_command(args, voltages_reading::CHECK, outputs, out)
}

fn judge_resistor_currents(
    req: &PoolRequest<'_>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    use resistor_currents_reading as resistors;
    let mut report: ResistorCurrentsReport = read_report(
        DESCRIPTORS,
        req.report,
        "ResistorCurrentsReport",
        |r: &ResistorCurrentsReport| r.cell.as_str(),
    )?;
    check_report_pdk(req, &report.pdk)?;
    let (entries, no_check) = pool_read_from(req.listed, req.key)?;
    let no_check = circuit_opt_out(
        req,
        no_check,
        &report.declared,
        &report.no_operating_point,
        &report.no_activity,
        report.unanswered,
    );
    let (problems, marks) =
        resistors::judge(&report, req.block, &no_check, &known(&entries), req.kind)
            .expect("a resistor current check, by the command's name");
    resistors::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "ResistorCurrentsReport",
        &outputs.join(req.output_filename),
        out,
    )?;
    let summary = resistors::summary(&report, req.kind)
        .expect("a resistor current check, by the command's name");
    print(out, &summary)?;
    let name = resistors::name(req.kind).expect("a resistor current check's name");
    finish_pool(
        req,
        problems,
        &no_check,
        report.declared.is_empty(),
        report.unanswered,
        report.unchecked,
        &format!("The {name} check fails:"),
        out,
    )
}

/// The resistor current test, or its guideline's, the current that the PDK
/// prefers, by the command's name, the check's key
/// (`check_resistor_currents`): the report by the target's opt-out and the
/// shortfalls that it lists, the verdict's marks made on it
/// (`apply_marks`).
pub fn resistor_currents(
    args: &Arguments,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<bool, Raised> {
    run_pool_command(args, args.command.as_str(), outputs, out)
}

fn judge_high_voltage_wells(
    req: &PoolRequest<'_>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    use high_voltage_wells_reading as wells;
    let mut report: HighVoltageWellsReport = read_report(
        DESCRIPTORS,
        req.report,
        "HighVoltageWellsReport",
        |r: &HighVoltageWellsReport| r.cell.as_str(),
    )?;
    check_report_pdk(req, &report.pdk)?;
    let (entries, no_check) = pool_read_from(req.listed, req.key)?;
    let no_check = circuit_opt_out(
        req,
        no_check,
        &report.declared,
        &report.no_operating_point,
        &report.no_activity,
        report.unanswered,
    );
    let (problems, marks) = wells::judge(&report, req.block, &no_check, &known(&entries));
    wells::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "HighVoltageWellsReport",
        &outputs.join(req.output_filename),
        out,
    )?;
    let summary = wells::summary(&report)
        .map_err(|said| Raised::new("ledare.quantity.quantity.QuantityError", said))?;
    print(out, &summary)?;
    finish_pool(
        req,
        problems,
        &no_check,
        report.declared.is_empty(),
        report.unanswered,
        report.unchecked,
        "The high-voltage wells' check fails:",
        out,
    )
}

/// The high-voltage wells' test (`check_high_voltage_wells`): the report by
/// the target's opt-out and the shortfalls that it lists, the verdict's
/// marks made on it (`apply_marks`); of a rule's voltage that doesn't
/// convert, the summary's QuantityError, of quantity.py's words.
pub fn high_voltage_wells(
    args: &Arguments,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<bool, Raised> {
    run_pool_command(args, high_voltage_wells_reading::CHECK, outputs, out)
}

fn judge_diode_bias(
    req: &PoolRequest<'_>,
    resolve_taken: impl FnOnce(&str, &[&str]) -> Result<listing::Taken, Raised>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<PoolVerdict, Raised> {
    use diode_bias_reading as diodes;
    let mut report: DiodeBiasReport = read_report(
        DESCRIPTORS,
        req.report,
        "DiodeBiasReport",
        |r: &DiodeBiasReport| r.cell.as_str(),
    )?;
    check_report_pdk(req, &report.pdk)?;
    let (entries, no_check) = pool_read_from(req.listed, req.key)?;
    let no_check = circuit_opt_out(
        req,
        no_check,
        &report.declared,
        &report.no_operating_point,
        &report.no_activity,
        report.unanswered,
    );
    let estimated: Vec<&str> = report
        .estimated
        .iter()
        .map(|e| e.estimate.as_str())
        .collect();
    let taken = resolve_taken(&report.pdk, &estimated)?;
    // What the target takes, as diode_bias_reading.py's `_taken` gives it:
    // its declines, and its figures, by estimate, then figure.
    let taken = diodes::Taken {
        declined: taken
            .declined
            .items
            .iter()
            .map(|(name, _)| name.clone())
            .collect(),
        figures: taken.figures,
    };
    let (problems, marks) =
        diodes::judge(&mut report, req.block, &no_check, &known(&entries), &taken);
    diodes::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "DiodeBiasReport",
        &outputs.join(req.output_filename),
        out,
    )?;
    print(out, &diodes::summary(&report))?;
    finish_pool(
        req,
        problems,
        &no_check,
        report.declared.is_empty(),
        report.unanswered,
        report.unchecked,
        "The diode bias check fails:",
        out,
    )
}

/// The diode bias test (`check_diode_bias`): the report by the target's
/// opt-out, what it takes of Ledare's estimate of the figure and the
/// forward-biased diodes that it lists, the verdict's marks made on it
/// (`apply_marks`).
pub fn diode_bias(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    run_pool_command(args, diode_bias_reading::CHECK, outputs, out)
}
