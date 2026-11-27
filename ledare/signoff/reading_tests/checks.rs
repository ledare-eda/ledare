//! The tests of a layout's checks that the program judges, each as
//! reading.py's `check_*` judged its report: read in the same order, its
//! errors raised where the Python raised them, of their Python class and
//! words (`Raised`), its report marked by its judge's crate, as the
//! crate marks a `&mut` report, then written as textproto to the test's
//! undeclared outputs, and what it says printed.

use std::io::Write;
use std::path::Path;

use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use listing::{Bytes, Dict, Entry};
use lvs_report_rust_proto::ledare::LvsReport;
use matching_report_rust_proto::ledare::MatchingReport;
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use symmetry_report_rust_proto::ledare::SymmetryReport;
use tests_program::command::Arguments;
use tests_program::files::{
    Raised, coded, copyfile, listing_failure, print, print_problems, read_report, reader, runfile,
    taken, words, write_report,
};
use tests_program::int_max_str_digits;
use voltages_report_rust_proto::ledare::VoltagesReport;

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;

/// The descriptors of the reports that the program writes, of their files
/// and of those that they import, which it writes them by.
pub(crate) static DESCRIPTORS: &[u8] = include_bytes!(env!("READING_REPORT_DESCRIPTORS"));

/// `(entries, no_check)` for `check` from the `--listed` arguments
/// (`pool_reading.read`).
fn pool_read(args: &Arguments, check: &str) -> Result<(Dict<Entry>, String), Raised> {
    let listed = args.all("--listed");
    let mut read = reader();
    pool_reading::read(&coded(&listed), check, &mut read).map_err(listing_failure)
}

/// The entries as the pool checks' crates take them, in their order.
fn known(entries: &Dict<Entry>) -> Vec<(Bytes, pool_reading::Listed)> {
    entries
        .items
        .iter()
        .map(|(name, entry)| {
            (
                name.clone(),
                pool_reading::Listed {
                    why: entry.why.as_bytes().to_vec(),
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
fn value_error(said: Bytes) -> Raised {
    Raised::new("ValueError", words(&said))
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
    let max_digits = int_max_str_digits();
    let listed = args.all("--listed");
    let mut read = reader();
    let (entries, unchecked) =
        listing::listed(&coded(&listed), &[SYMMETRY, DROPS], &mut read).map_err(listing_failure)?;
    if unchecked.get(SYMMETRY.as_bytes()).is_some() {
        return Err(Raised::new(
            "ValueError",
            format!("--listed names {SYMMETRY} unchecked"),
        ));
    }
    let pairs = |check: &str| -> Vec<(Bytes, Bytes)> {
        entries
            .get(check.as_bytes())
            .expect("a check that the test reads")
            .items
            .iter()
            .map(|(item, entry)| (item.clone(), entry.why.as_bytes().to_vec()))
            .collect()
    };
    let listing = layout_reading::listing_of(&pairs(SYMMETRY), &pairs(DROPS), max_digits)
        .map_err(value_error)?;
    let no_drops = unchecked.get(DROPS.as_bytes()).cloned().unwrap_or_default();
    let mut marks = Vec::new();
    let mut problems = layout_reading::parasitic_problems(&report, &listing.parasitics, &mut marks);
    layout_reading::apply(&mut report, &marks);
    marks.clear();
    let found = layout_reading::rule_problems(&report, &listing.rules, max_digits, &mut marks);
    layout_reading::apply(&mut report, &marks);
    problems.extend(found.map_err(value_error)?);
    marks.clear();
    let found = layout_reading::drops_problems(
        &report,
        &listing.drops,
        no_drops.as_bytes(),
        max_digits,
        &mut marks,
    );
    layout_reading::apply(&mut report, &marks);
    problems.extend(found.map_err(value_error)?);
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
    Raised::new(class, words(&said))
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
    let mut problems: Vec<Bytes> = Vec::new();
    if report.error.is_empty() {
        let taken = taken(args, &report.pdk.clone())?;
        let (taking, groups) = matching::as_taken(&report, &taken);
        matching::apply_taking(&mut report, &groups).map_err(matching_raised)?;
        problems = taking;
        let max_digits = int_max_str_digits();
        let (entries, _) = pool_read(args, matching::CHECK)?;
        let entries: Vec<(Bytes, Bytes)> = entries
            .items
            .iter()
            .map(|(item, entry)| (item.clone(), entry.why.as_bytes().to_vec()))
            .collect();
        let known = matching::rules_of(&entries, max_digits).map_err(value_error)?;
        let marked = matching::mark_known(&report, &known, max_digits);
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
    problems.extend(
        matching::problems(&report)
            .into_iter()
            .map(String::into_bytes),
    );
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
        electromigration_reading::Refusal::Unencodable => {
            unreachable!("a mark of a lone surrogate, which no str of the program holds")
        }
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
        .map(|(name, entry)| (name.clone(), entry.why.as_bytes().to_vec(), entry.at_most))
        .collect();
    electromigration_reading::wires_of(&given)
        .map_err(|said| Raised::new("ValueError", words(&said)))
}

/// The electromigration test (`check_electromigration`): what the target
/// takes of Ledare's estimates, its opt-out and the shortfalls that it and
/// its children list.
pub fn electromigration(
    args: &Arguments,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<bool, Raised> {
    use electromigration_reading as em;
    let mut report: ElectromigrationReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "ElectromigrationReport",
        |r: &ElectromigrationReport| r.cell.as_str(),
    )?;
    let taken = taken(args, &report.pdk.clone())?;
    let mut events = Vec::new();
    let mut problems =
        em::as_taken(&mut report, &taken, &mut events).map_err(electromigration_raised)?;
    let (entries, no_check) = pool_read(args, em::CHECK)?;
    let wires = wires_of(&entries)?;
    // What each child's own target lists (`known_children`), of those that
    // list any.
    let listed_children = args.all("--listed-child");
    let mut read = reader();
    let (by_target, _) =
        listing::listed_children(&coded(&listed_children), &[em::CHECK], &mut read)
            .map_err(listing_failure)?;
    let mut children: Vec<(Bytes, Vec<(Bytes, Bytes)>)> = Vec::new();
    for (target, checks) in &by_target.items {
        let listed = checks
            .get(em::CHECK.as_bytes())
            .expect("the check that the test reads");
        let wires = wires_of(listed)?;
        if !wires.is_empty() {
            children.push((
                target.clone(),
                wires.into_iter().map(|(key, _)| key).collect(),
            ));
        }
    }
    problems.extend(
        em::judge(
            &mut report,
            args.one("--block").as_bytes(),
            no_check.as_bytes(),
            &wires,
            &children,
            &mut events,
        )
        .map_err(electromigration_raised)?,
    );
    write_report(
        DESCRIPTORS,
        &report,
        "ElectromigrationReport",
        &outputs.join("electromigration_report.txtpb"),
        out,
    )?;
    print(out, &em::summary(&report))?;
    print_problems(out, "The electromigration check fails:", &problems)?;
    Ok(problems.is_empty())
}

/// What the poly checks' crate raised, as the Python raised it.
fn poly_raised(raised: poly_currents_reading::Raised) -> Raised {
    match raised {
        poly_currents_reading::Raised::Key(key) => {
            Raised::new("KeyError", python_format::repr(&words(&key)))
        }
        poly_currents_reading::Raised::Unencodable | poly_currents_reading::Raised::Pin(_) => {
            unreachable!("a lone surrogate or a pin of no float, which the program never gives")
        }
        other => {
            let (class, said) = other.python();
            Raised::new(class, said)
        }
    }
}

/// The poly current test, or its guideline's, narrow poly, by the
/// command's name (`check_poly_currents`).
pub fn poly_currents(
    args: &Arguments,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<bool, Raised> {
    use poly_currents_reading as poly;
    let check = args.command.as_str();
    let mut report: PolyCurrentsReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "PolyCurrentsReport",
        |r: &PolyCurrentsReport| r.cell.as_str(),
    )?;
    let taken = taken(args, &report.pdk.clone())?;
    let (entries, no_check) = pool_read(args, check)?;
    let mut events = Vec::new();
    let problems = poly::judge(
        &mut report,
        args.one("--block").as_bytes(),
        no_check.as_bytes(),
        &known(&entries),
        check.as_bytes(),
        &taken,
        &mut events,
    )
    .map_err(poly_raised)?;
    write_report(
        DESCRIPTORS,
        &report,
        "PolyCurrentsReport",
        &outputs.join(format!("{check}_report.txtpb")),
        out,
    )?;
    let summary = poly::summary(&report, check.as_bytes()).map_err(poly_raised)?;
    print(out, &summary)?;
    let name = poly::name(check.as_bytes()).expect("a poly check's name");
    print_problems(out, &format!("The {name} check fails:"), &problems)?;
    Ok(problems.is_empty())
}

/// The hot carrier test (`check_hot_carriers`): the report by the target's
/// opt-out, what it takes of Ledare's estimates and the shortfalls that it
/// lists, and what it would list where it fails.
pub fn hot_carriers(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    use hot_carriers_reading as hot;
    let mut report: HotCarriersReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "HotCarriersReport",
        |r: &HotCarriersReport| r.cell.as_str(),
    )?;
    let (entries, no_check) = pool_read(args, hot::CHECK)?;
    let known = known(&entries);
    let taken = taken(args, &report.pdk.clone())?;
    let mut events = Vec::new();
    let problems = hot::judge(
        &mut report,
        args.one("--block").as_bytes(),
        no_check.as_bytes(),
        &known,
        &taken,
        &mut events,
    )
    .map_err(|_| Raised::new("ZeroDivisionError", hot::DIVISION_BY_ZERO))?;
    write_report(
        DESCRIPTORS,
        &report,
        "HotCarriersReport",
        &outputs.join(format!("{}_report.txtpb", hot::CHECK)),
        out,
    )?;
    print(out, &hot::summary(&report))?;
    if !problems.is_empty() {
        print_problems(out, &format!("The {} check fails:", hot::NAME), &problems)?;
        let block = args.one("--block");
        let target = block.rsplit_once(':').map_or(block, |(_, after)| after);
        let listed = hot::to_list(&report, &known, target.as_bytes()).map_err(|raised| {
            let (class, said) = raised.python();
            Raised::new(class, said)
        })?;
        if !listed.is_empty() {
            print(out, &format!("\n{}", words(&listed)))?;
        }
    }
    Ok(problems.is_empty())
}

/// What a judge's crate refused, as the Python raised it, of its class and
/// its words (every judge crate's `Raised::python`).
fn python_raised((class, said): (&'static str, Bytes)) -> Raised {
    Raised::new(class, words(&said))
}

/// The voltage test (`check_voltages`): the report as its target holds it
/// (`voltages_reading.hold`), by what it takes of Ledare's estimates and its
/// own figures for its devices' transients on the report's PDK, then judged
/// by its opt-out and the shortfalls that it lists; and what it would list,
/// where it fails.
pub fn voltages(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    use voltages_reading as volts;
    let measured: VoltagesReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "VoltagesReport",
        |r: &VoltagesReport| r.cell.as_str(),
    )?;
    let (entries, no_check) = pool_read(args, volts::CHECK)?;
    let taken = taken(args, &measured.pdk.clone())?;
    let figures = listing::transient_figures(&coded(&args.all("--transient-figure")))
        .map_err(|said| Raised::new("ValueError", words(&said)))?;
    let mut own: Dict<volts::TransientFigure> = Dict::new();
    if let Some(given) = figures.get(measured.pdk.as_bytes()) {
        for (class, figure) in &given.items {
            own.set(
                class,
                volts::TransientFigure {
                    peak: figure.peak,
                    duty: figure.duty,
                    why: figure.why.clone(),
                },
            );
        }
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
    let mut problems: Vec<Bytes> = Vec::new();
    for issue in &held.issues {
        if !problems.contains(&issue.message) {
            problems.push(issue.message.clone());
        }
    }
    problems.extend(held.figure_problems.iter().cloned());
    let known = known(&entries);
    let mut marks = Vec::new();
    problems.extend(
        volts::judge(
            &mut report,
            args.one("--block").as_bytes(),
            no_check.as_bytes(),
            &known,
            &mut marks,
        )
        .map_err(|raised| python_raised(raised.python()))?,
    );
    write_report(
        DESCRIPTORS,
        &report,
        "VoltagesReport",
        &outputs.join("voltages_report.txtpb"),
        out,
    )?;
    print(out, &volts::summary(&report))?;
    if !problems.is_empty() {
        print_problems(out, "The voltage check fails:", &problems)?;
        let block = args.one("--block");
        let target = block.rsplit_once(':').map_or(block, |(_, after)| after);
        let listed = volts::to_list(&report, &known, &taken, target.as_bytes())
            .map_err(|raised| python_raised(raised.python()))?;
        if !listed.is_empty() {
            print(out, &format!("\n{}", words(&listed)))?;
        }
    }
    Ok(problems.is_empty())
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
    use resistor_currents_reading as resistors;
    let check = args.command.as_str();
    let mut report: ResistorCurrentsReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "ResistorCurrentsReport",
        |r: &ResistorCurrentsReport| r.cell.as_str(),
    )?;
    let (entries, no_check) = pool_read(args, check)?;
    let (problems, marks) = resistors::judge(
        &report,
        args.one("--block").as_bytes(),
        no_check.as_bytes(),
        &known(&entries),
        check.as_bytes(),
    )
    .expect("a resistor current check, by the command's name");
    resistors::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "ResistorCurrentsReport",
        &outputs.join(format!("{check}_report.txtpb")),
        out,
    )?;
    let summary = resistors::summary(&report, check.as_bytes())
        .expect("a resistor current check, by the command's name");
    print(out, &summary)?;
    let name = resistors::name(check.as_bytes()).expect("a resistor current check's name");
    print_problems(out, &format!("The {name} check fails:"), &problems)?;
    Ok(problems.is_empty())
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
    use high_voltage_wells_reading as wells;
    let mut report: HighVoltageWellsReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "HighVoltageWellsReport",
        |r: &HighVoltageWellsReport| r.cell.as_str(),
    )?;
    let (entries, no_check) = pool_read(args, wells::CHECK)?;
    let (problems, marks) = wells::judge(
        &report,
        args.one("--block").as_bytes(),
        no_check.as_bytes(),
        &known(&entries),
    );
    wells::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "HighVoltageWellsReport",
        &outputs.join(format!("{}_report.txtpb", wells::CHECK)),
        out,
    )?;
    let summary = wells::summary(&report)
        .map_err(|said| Raised::new("ledare.quantity.quantity.QuantityError", said))?;
    print(out, &summary)?;
    print_problems(out, "The high-voltage wells' check fails:", &problems)?;
    Ok(problems.is_empty())
}

/// The diode bias test (`check_diode_bias`): the report by the target's
/// opt-out, what it takes of Ledare's estimate of the figure and the
/// forward-biased diodes that it lists, the verdict's marks made on it
/// (`apply_marks`).
pub fn diode_bias(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    use diode_bias_reading as diodes;
    let mut report: DiodeBiasReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "DiodeBiasReport",
        |r: &DiodeBiasReport| r.cell.as_str(),
    )?;
    let (entries, no_check) = pool_read(args, diodes::CHECK)?;
    let taken = taken(args, &report.pdk.clone())?;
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
    let (problems, marks) = diodes::judge(
        &mut report,
        args.one("--block").as_bytes(),
        no_check.as_bytes(),
        &known(&entries),
        &taken,
    );
    diodes::apply_marks(&mut report, &marks).map_err(|raised| python_raised(raised.python()))?;
    write_report(
        DESCRIPTORS,
        &report,
        "DiodeBiasReport",
        &outputs.join(format!("{}_report.txtpb", diodes::CHECK)),
        out,
    )?;
    print(out, &diodes::summary(&report))?;
    print_problems(out, "The diode bias check fails:", &problems)?;
    Ok(problems.is_empty())
}
