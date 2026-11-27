//! The tests of a layout's checks that the program judges, each as
//! reading.py's `check_*` judged its report: read in the same order, its
//! errors raised where the Python raised them, of their Python class and
//! words (`Raised`), its report marked by its judge's crate, as the
//! crate marks a `&mut` report, then written as textproto to the test's
//! undeclared outputs, and what it says printed.

use std::io::Write;
use std::path::Path;

use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use listing::{Bytes, Dict, Entry};
use lvs_report_rust_proto::ledare::LvsReport;
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use tests_program::command::Arguments;
use tests_program::files::{
    Raised, coded, copyfile, listing_failure, print, print_problems, read_report, reader, runfile,
    taken, words, write_report,
};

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
