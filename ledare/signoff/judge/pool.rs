// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Judging for `CHECK_TOOL_SHAPE_POOL_CHECK` entries across all 9 pool-check
//! families, matching `ledare/signoff/reading_tests/checks.rs`:
//! - `electromigration`
//! - `voltages`
//! - `resistor_currents` and `preferred_resistor_currents`
//! - `high_voltage_wells`
//! - `poly_currents` and `narrow_poly`
//! - `hot_carriers`
//! - `diode_bias`

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use list_rust_proto::ledare::CheckEntry;
use listing::{Dict, Entry, Taken};
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use tests_program::files::{
    Raised, listing_failure, print, print_problems, read_report, reader, write_report,
};
use voltages_report_rust_proto::ledare::VoltagesReport;

use crate::arguments::{EntryArgs, ParsedArgs};
use crate::common::{
    DESCRIPTORS, EntryVerdict, merge_taken, missing_report_problem, opt_out_skip_reason,
    python_raised, taken_from, unanswered_report_problem,
};

fn known_pool(entries: &Dict<Entry>) -> Vec<(String, pool_reading::Listed)> {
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

fn electromigration_raised(refusal: electromigration_reading::Refusal) -> Raised {
    match refusal {
        electromigration_reading::Refusal::DivisionByZero => Raised::new(
            "ZeroDivisionError",
            electromigration_reading::DIVISION_BY_ZERO,
        ),
    }
}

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

/// Resolves the `Taken` estimates for a pool check from its entry-level
/// `--estimates` and any global `--estimates` matching `report_estimated`.
fn resolve_pool_taken(
    entry_args: &EntryArgs,
    pdk: &str,
    report_estimated: &[EstimatedFigure],
    global_taken: &Taken,
    claimed_global_estimates: &mut HashSet<String>,
) -> Result<Taken, Raised> {
    let mut taken = taken_from(&entry_args.estimates, pdk)?;
    if !global_taken.declined.is_empty() || !global_taken.overridden.is_empty() {
        let names: HashSet<String> = report_estimated
            .iter()
            .map(|e| e.estimate.clone())
            .collect();
        for name in &names {
            claimed_global_estimates.insert(name.clone());
        }
        merge_taken(&mut taken, &global_taken.of(&names));
    }
    Ok(taken)
}

/// Finalizes a pool check's verdict, distinguishing a valid opt-out (`Skipped`),
/// an unanswered report on an implemented check (`Failed`), check failures
/// (`Failed`), and passing (`Passed`).
#[allow(clippy::too_many_arguments)]
fn finalize_pool(
    key: &str,
    mut problems: Vec<String>,
    no_check: &str,
    report_unchecked: &str,
    unanswered: bool,
    heading: &str,
    out: &mut dyn Write,
    extra_on_failure: Option<String>,
) -> Result<EntryVerdict, Raised> {
    if unanswered && no_check.is_empty() {
        problems.push(unanswered_report_problem(key, report_unchecked));
    }
    if !problems.is_empty() {
        print_problems(out, heading, &problems)?;
        if let Some(extra) = extra_on_failure
            && !extra.is_empty()
        {
            print(out, &format!("\n{extra}"))?;
        }
        return Ok(EntryVerdict::Failed(problems));
    }
    if !no_check.is_empty() && report_unchecked == no_check {
        return Ok(EntryVerdict::Skipped(opt_out_skip_reason(no_check)));
    }
    Ok(EntryVerdict::Passed)
}

/// Judges one `CHECK_TOOL_SHAPE_POOL_CHECK` entry.
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_pool_entry(
    entry: &CheckEntry,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
    global_taken: &Taken,
    claimed_global_estimates: &mut HashSet<String>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    let key = entry.key.as_str();
    let pool_kind = entry_args
        .and_then(|a| a.pool_check.as_deref())
        .unwrap_or(key);

    // Read listed exceptions and opt-out for this check key.
    let listed_args = entry_args.map(|a| a.listed.as_slice()).unwrap_or(&[]);
    let listed_refs: Vec<&str> = listed_args.iter().map(String::as_str).collect();
    let (entries, no_check) =
        pool_reading::read(&listed_refs, key, &mut reader()).map_err(listing_failure)?;

    let Some(ea) = entry_args else {
        let problem = missing_report_problem(key);
        print_problems(
            out,
            &format!("The {key} check fails:"),
            std::slice::from_ref(&problem),
        )?;
        return Ok(EntryVerdict::Failed(vec![problem]));
    };

    let Some(report_rlocation) = ea.report.as_deref() else {
        if !no_check.is_empty() {
            if entries.is_empty() {
                print(out, &format!("{key}: opted out: {no_check}"))?;
                return Ok(EntryVerdict::Skipped(opt_out_skip_reason(&no_check)));
            }
            let problems: Vec<String> = entries
                .items
                .iter()
                .map(|(item, _)| pool_reading::unmeasured_problem(item, "", &no_check))
                .collect();
            print_problems(out, &format!("The {key} check fails:"), &problems)?;
            return Ok(EntryVerdict::Failed(problems));
        }
        let problem = missing_report_problem(key);
        print_problems(
            out,
            &format!("The {key} check fails:"),
            std::slice::from_ref(&problem),
        )?;
        return Ok(EntryVerdict::Failed(vec![problem]));
    };

    let block = all_args.global.block.as_str();

    match pool_kind {
        "electromigration" => judge_electromigration(
            key,
            report_rlocation,
            block,
            ea,
            &entries,
            &no_check,
            global_taken,
            claimed_global_estimates,
            outputs,
            out,
        ),
        "voltages" => judge_voltages(
            key,
            report_rlocation,
            block,
            ea,
            &entries,
            &no_check,
            global_taken,
            claimed_global_estimates,
            outputs,
            out,
        ),
        "resistor_currents" | "preferred_resistor_currents" => judge_resistor_currents(
            key,
            pool_kind,
            report_rlocation,
            block,
            &entries,
            &no_check,
            outputs,
            out,
        ),
        "high_voltage_wells" => judge_high_voltage_wells(
            key,
            report_rlocation,
            block,
            &entries,
            &no_check,
            outputs,
            out,
        ),
        "poly_currents" | "narrow_poly" => judge_poly_currents(
            key,
            pool_kind,
            report_rlocation,
            block,
            ea,
            &entries,
            &no_check,
            global_taken,
            claimed_global_estimates,
            outputs,
            out,
        ),
        "hot_carriers" => judge_hot_carriers(
            key,
            report_rlocation,
            block,
            ea,
            &entries,
            &no_check,
            global_taken,
            claimed_global_estimates,
            outputs,
            out,
        ),
        "diode_bias" => judge_diode_bias(
            key,
            report_rlocation,
            block,
            ea,
            &entries,
            &no_check,
            global_taken,
            claimed_global_estimates,
            outputs,
            out,
        ),
        other => Err(Raised::new(
            "ValueError",
            format!("{key}: unknown pool check kind {other:?}"),
        )),
    }
}

#[allow(clippy::too_many_arguments)]
fn judge_electromigration(
    key: &str,
    report_rlocation: &str,
    block: &str,
    ea: &EntryArgs,
    entries: &Dict<Entry>,
    no_check: &str,
    global_taken: &Taken,
    claimed_global_estimates: &mut HashSet<String>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    use electromigration_reading as em;
    let mut report: ElectromigrationReport = read_report(
        DESCRIPTORS,
        report_rlocation,
        "ElectromigrationReport",
        |r: &ElectromigrationReport| r.cell.as_str(),
    )?;
    let taken = resolve_pool_taken(
        ea,
        &report.pdk,
        &report.estimated,
        global_taken,
        claimed_global_estimates,
    )?;
    let mut events = Vec::new();
    let mut problems =
        em::as_taken(&mut report, &taken, &mut events).map_err(electromigration_raised)?;
    let wires = wires_of(entries)?;
    let child_refs: Vec<&str> = ea.listed_child.iter().map(String::as_str).collect();
    let mut read = reader();
    let (by_target, _) =
        listing::listed_children(&child_refs, &[key], &mut read).map_err(listing_failure)?;
    let mut children: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (target, checks) in &by_target.items {
        let listed = checks.get(key).expect("the check that the test reads");
        let child_wires = wires_of(listed)?;
        if !child_wires.is_empty() {
            children.push((
                target.clone(),
                child_wires.into_iter().map(|(wire, _)| wire).collect(),
            ));
        }
    }
    problems.extend(em::judge(
        &mut report,
        block,
        no_check,
        &wires,
        &children,
        &mut events,
    ));
    write_report(
        DESCRIPTORS,
        &report,
        "ElectromigrationReport",
        &outputs.join(format!("{key}_report.txtpb")),
        out,
    )?;
    print(out, &em::summary(&report))?;
    finalize_pool(
        key,
        problems,
        no_check,
        &report.unchecked,
        false,
        "The electromigration check fails:",
        out,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn judge_voltages(
    key: &str,
    report_rlocation: &str,
    block: &str,
    ea: &EntryArgs,
    entries: &Dict<Entry>,
    no_check: &str,
    global_taken: &Taken,
    claimed_global_estimates: &mut HashSet<String>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    use voltages_reading as volts;
    let measured: VoltagesReport = read_report(
        DESCRIPTORS,
        report_rlocation,
        "VoltagesReport",
        |r: &VoltagesReport| r.cell.as_str(),
    )?;
    let taken = resolve_pool_taken(
        ea,
        &measured.pdk,
        &measured.estimated,
        global_taken,
        claimed_global_estimates,
    )?;
    let transient_refs: Vec<&str> = ea.transient_figures.iter().map(String::as_str).collect();
    let figures =
        listing::transient_figures(&transient_refs, &mut reader()).map_err(listing_failure)?;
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
    let held = volts::hold(&measured, &taken, &own);
    let mut report = measured.clone();
    volts::apply_held(&mut report, &held.events);
    if let Some(kind) = held.refused {
        return Err(python_raised(volts::Raised::Key(kind).python()));
    }
    let mut problems: Vec<String> = Vec::new();
    for issue in &held.issues {
        if !problems.contains(&issue.message) {
            problems.push(issue.message.clone());
        }
    }
    problems.extend(held.figure_problems.iter().cloned());
    let known = known_pool(entries);
    let mut marks = Vec::new();
    problems.extend(
        volts::judge(&mut report, block, no_check, &known, &mut marks)
            .map_err(|raised| python_raised(raised.python()))?,
    );
    write_report(
        DESCRIPTORS,
        &report,
        "VoltagesReport",
        &outputs.join(format!("{key}_report.txtpb")),
        out,
    )?;
    print(out, &volts::summary(&report))?;
    let extra = if !problems.is_empty() {
        let target = block.rsplit_once(':').map_or(block, |(_, after)| after);
        Some(
            volts::to_list(&report, &known, &taken, target)
                .map_err(|raised| python_raised(raised.python()))?,
        )
    } else {
        None
    };
    finalize_pool(
        key,
        problems,
        no_check,
        &report.unchecked,
        report.unanswered,
        "The voltage check fails:",
        out,
        extra,
    )
}

#[allow(clippy::too_many_arguments)]
fn judge_resistor_currents(
    key: &str,
    pool_kind: &str,
    report_rlocation: &str,
    block: &str,
    entries: &Dict<Entry>,
    no_check: &str,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    use resistor_currents_reading as resistors;
    let mut report: ResistorCurrentsReport = read_report(
        DESCRIPTORS,
        report_rlocation,
        "ResistorCurrentsReport",
        |r: &ResistorCurrentsReport| r.cell.as_str(),
    )?;
    let (problems, marks) =
        resistors::judge(&report, block, no_check, &known_pool(entries), pool_kind)
            .expect("a resistor current check kind");
    resistors::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "ResistorCurrentsReport",
        &outputs.join(format!("{key}_report.txtpb")),
        out,
    )?;
    let summary = resistors::summary(&report, pool_kind).expect("a resistor current check kind");
    print(out, &summary)?;
    let name = resistors::name(pool_kind).expect("a resistor current check name");
    finalize_pool(
        key,
        problems,
        no_check,
        &report.unchecked,
        report.unanswered,
        &format!("The {name} check fails:"),
        out,
        None,
    )
}

fn judge_high_voltage_wells(
    key: &str,
    report_rlocation: &str,
    block: &str,
    entries: &Dict<Entry>,
    no_check: &str,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    use high_voltage_wells_reading as wells;
    let mut report: HighVoltageWellsReport = read_report(
        DESCRIPTORS,
        report_rlocation,
        "HighVoltageWellsReport",
        |r: &HighVoltageWellsReport| r.cell.as_str(),
    )?;
    let (problems, marks) = wells::judge(&report, block, no_check, &known_pool(entries));
    wells::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "HighVoltageWellsReport",
        &outputs.join(format!("{key}_report.txtpb")),
        out,
    )?;
    let summary = wells::summary(&report)
        .map_err(|said| Raised::new("ledare.quantity.quantity.QuantityError", said))?;
    print(out, &summary)?;
    finalize_pool(
        key,
        problems,
        no_check,
        &report.unchecked,
        report.unanswered,
        "The high-voltage wells' check fails:",
        out,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn judge_poly_currents(
    key: &str,
    pool_kind: &str,
    report_rlocation: &str,
    block: &str,
    ea: &EntryArgs,
    entries: &Dict<Entry>,
    no_check: &str,
    global_taken: &Taken,
    claimed_global_estimates: &mut HashSet<String>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    use poly_currents_reading as poly;
    let mut report: PolyCurrentsReport = read_report(
        DESCRIPTORS,
        report_rlocation,
        "PolyCurrentsReport",
        |r: &PolyCurrentsReport| r.cell.as_str(),
    )?;
    let taken = resolve_pool_taken(
        ea,
        &report.pdk,
        &report.estimated,
        global_taken,
        claimed_global_estimates,
    )?;
    let mut events = Vec::new();
    let problems = poly::judge(
        &mut report,
        block,
        no_check,
        &known_pool(entries),
        pool_kind,
        &taken,
        &mut events,
    )
    .map_err(poly_raised)?;
    write_report(
        DESCRIPTORS,
        &report,
        "PolyCurrentsReport",
        &outputs.join(format!("{key}_report.txtpb")),
        out,
    )?;
    let summary = poly::summary(&report, pool_kind).map_err(poly_raised)?;
    print(out, &summary)?;
    let name = poly::name(pool_kind).expect("a poly check name");
    finalize_pool(
        key,
        problems,
        no_check,
        &report.unchecked,
        report.unanswered,
        &format!("The {name} check fails:"),
        out,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn judge_hot_carriers(
    key: &str,
    report_rlocation: &str,
    block: &str,
    ea: &EntryArgs,
    entries: &Dict<Entry>,
    no_check: &str,
    global_taken: &Taken,
    claimed_global_estimates: &mut HashSet<String>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    use hot_carriers_reading as hot;
    let mut report: HotCarriersReport = read_report(
        DESCRIPTORS,
        report_rlocation,
        "HotCarriersReport",
        |r: &HotCarriersReport| r.cell.as_str(),
    )?;
    let known = known_pool(entries);
    let taken = resolve_pool_taken(
        ea,
        &report.pdk,
        &report.estimated,
        global_taken,
        claimed_global_estimates,
    )?;
    let mut events = Vec::new();
    let problems = hot::judge(&mut report, block, no_check, &known, &taken, &mut events)
        .map_err(|_| Raised::new("ZeroDivisionError", hot::DIVISION_BY_ZERO))?;
    write_report(
        DESCRIPTORS,
        &report,
        "HotCarriersReport",
        &outputs.join(format!("{key}_report.txtpb")),
        out,
    )?;
    print(out, &hot::summary(&report))?;
    let extra = if !problems.is_empty() {
        let target = block.rsplit_once(':').map_or(block, |(_, after)| after);
        Some(
            hot::to_list(&report, &known, target)
                .map_err(|raised| python_raised(raised.python()))?,
        )
    } else {
        None
    };
    finalize_pool(
        key,
        problems,
        no_check,
        &report.unchecked,
        report.unanswered,
        &format!("The {} check fails:", hot::NAME),
        out,
        extra,
    )
}

#[allow(clippy::too_many_arguments)]
fn judge_diode_bias(
    key: &str,
    report_rlocation: &str,
    block: &str,
    ea: &EntryArgs,
    entries: &Dict<Entry>,
    no_check: &str,
    global_taken: &Taken,
    claimed_global_estimates: &mut HashSet<String>,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    use diode_bias_reading as diodes;
    let mut report: DiodeBiasReport = read_report(
        DESCRIPTORS,
        report_rlocation,
        "DiodeBiasReport",
        |r: &DiodeBiasReport| r.cell.as_str(),
    )?;
    let taken = resolve_pool_taken(
        ea,
        &report.pdk,
        &report.estimated,
        global_taken,
        claimed_global_estimates,
    )?;
    let diode_taken = diodes::Taken {
        declined: taken
            .declined
            .items
            .iter()
            .map(|(name, _)| name.clone())
            .collect(),
        figures: taken.figures,
    };
    let (problems, marks) = diodes::judge(
        &mut report,
        block,
        no_check,
        &known_pool(entries),
        &diode_taken,
    );
    diodes::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "DiodeBiasReport",
        &outputs.join(format!("{key}_report.txtpb")),
        out,
    )?;
    print(out, &diodes::summary(&report))?;
    finalize_pool(
        key,
        problems,
        no_check,
        &report.unchecked,
        report.unanswered,
        "The diode bias check fails:",
        out,
        None,
    )
}
