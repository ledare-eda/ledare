//! The tests of a layout's checks that the program judges, each as
//! reading.py's `check_*` judged its report: read in the same order, its
//! errors raised where the Python raised them, of their Python class and
//! words (`Raised`), its report marked by its judge's crate, as the
//! crate marks a `&mut` report, then written as textproto to the test's
//! undeclared outputs, and what it says printed.

use std::io::Write;
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, Message};
use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use listing::{Bytes, Dict, Entry, Failure, Read, Unread};
use lvs_report_rust_proto::ledare::LvsReport;
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use python_os::{fs_repr, os_class, os_error, pathlib};

use crate::command::Arguments;

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;

/// The descriptors of the reports that the program writes, of their files
/// and of those that they import, which it writes them by.
static DESCRIPTORS: &[u8] = include_bytes!(env!("READING_REPORT_DESCRIPTORS"));

/// What the program raised, as the Python raised it: its class, by the
/// name that Python's traceback gives it, and its words. The program
/// writes it as the last line of a traceback and exits 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub class: String,
    pub words: String,
}

impl Raised {
    pub fn new(class: &str, words: impl Into<String>) -> Raised {
        Raised {
            class: class.to_string(),
            words: words.into(),
        }
    }

    /// The line that a traceback ends with, `<class>: <words>`, or the class
    /// alone of no words.
    pub fn line(&self) -> String {
        if self.words.is_empty() {
            self.class.clone()
        } else {
            format!("{}: {}", self.class, self.words)
        }
    }
}

impl From<(&'static str, String)> for Raised {
    fn from((class, words): (&'static str, String)) -> Raised {
        Raised::new(class, words)
    }
}

/// The words of `bytes`, a str's code points, which the program's strs,
/// of UTF-8, are.
fn words(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Whether Python raises `class` as an OSError, of its subclasses.
fn an_os_error(class: &str) -> bool {
    class == "OSError" || (1..=200).any(|code| os_class(code) == class)
}

/// The file at `rlocation`, as report_files.py's `runfile` gives it.
fn runfile(rlocation: &str) -> Result<PathBuf, Raised> {
    report_files::runfile(rlocation).map_err(Raised::from)
}

/// The bytes of the file at `path`, as `Path.read_bytes` reads them.
fn bytes_of(path: &Path) -> Result<Vec<u8>, Raised> {
    std::fs::read(path).map_err(|error| os_error(&error, path).into())
}

/// The report of `name`, of the package `ledare`, at `rlocation`, as
/// report_files.py's `read_report` reads it: the FileNotFoundError of one
/// that the runfiles don't hold, the OSError of one that can't be read,
/// protobuf's DecodeError of bytes that aren't one, its fields of a number
/// that it doesn't know or of another wire type than their own unknown,
/// as Python's protobuf reads them (`report_files::known_fields`), and the
/// ValueError of
/// one that names no cell, `cell` reading its cell.
fn read_report<M: Message + Default>(
    rlocation: &str,
    name: &str,
    cell: impl Fn(&M) -> &str,
) -> Result<M, Raised> {
    let bytes = bytes_of(&runfile(rlocation)?)?;
    let refused = || {
        Raised::new(
            "google.protobuf.message.DecodeError",
            format!("Error parsing message with type 'ledare.{name}'"),
        )
    };
    // Its known fields, as Python's protobuf reads them: a field of
    // another wire type than its own is unknown, not a refusal.
    let known = report_files::known_fields(DESCRIPTORS, &format!("ledare.{name}"), &bytes)
        .map_err(|_| refused())?;
    let report: M = DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&known)
        .map_err(|_| refused())?;
    if cell(&report).is_empty() {
        return Err(Raised::new(
            "ValueError",
            report_files::unnamed(rlocation, name),
        ));
    }
    Ok(report)
}

/// Writes `report`, of the message `name`, to `path` as textproto, saying
/// where (`write_report`).
fn write_report<M: Message>(
    report: &M,
    name: &str,
    path: &Path,
    out: &mut dyn Write,
) -> Result<(), Raised> {
    let text = report_files::text(
        DESCRIPTORS,
        &format!("ledare.{name}"),
        &report.encode_to_vec(),
    )
    .map_err(|why| Raised::new("ValueError", why))?;
    std::fs::write(path, text).map_err(|error| Raised::from(os_error(&error, path)))?;
    print(out, &format!("Report: {}", path.display()))
}

/// Python's `print(text)` to `out`: the text, then its newline, each a
/// write of its own, as print writes them to `sys.stdout` (`Stdout`), an
/// empty text too.
pub fn print(out: &mut dyn Write, text: &str) -> Result<(), Raised> {
    out.write_all(text.as_bytes())
        .and_then(|()| out.write_all(b"\n"))
        .map_err(printed)
}

/// What printing to stdout raised.
fn printed(error: std::io::Error) -> Raised {
    os_error_of(&error)
}

/// What printing to stdout raised, as its traceback's last line gives it.
pub fn printed_line(error: &std::io::Error) -> String {
    os_error_of(error).line()
}

/// Python's OSError of `error`, of no file.
fn os_error_of(error: &std::io::Error) -> Raised {
    match error.raw_os_error() {
        Some(code) => {
            let words = std::io::Error::from_raw_os_error(code).to_string();
            let words = words.split(" (os error").next().unwrap_or_default();
            Raised::new(os_class(code), format!("[Errno {code}] {words}"))
        }
        None => Raised::new("OSError", error.to_string()),
    }
}

/// The file at `src` copied to `dst`, as `shutil.copyfile` copies it: the
/// SameFileError of one file, the SpecialFileError of a named pipe, and
/// the OSError of each file that can't be opened, the source's first.
fn copyfile(src: &Path, dst: &Path) -> Result<(), Raised> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    if let (Ok(a), Ok(b)) = (std::fs::metadata(src), std::fs::metadata(dst))
        && (a.dev(), a.ino()) == (b.dev(), b.ino())
    {
        return Err(Raised::new(
            "shutil.SameFileError",
            format!(
                "PosixPath({}) and PosixPath({}) are the same file",
                fs_repr(src.as_os_str().as_encoded_bytes()),
                fs_repr(dst.as_os_str().as_encoded_bytes())
            ),
        ));
    }
    for path in [src, dst] {
        if std::fs::metadata(path).is_ok_and(|m| m.file_type().is_fifo()) {
            return Err(Raised::new(
                "shutil.SpecialFileError",
                format!("`{}` is a named pipe", path.display()),
            ));
        }
    }
    let bytes = bytes_of(src)?;
    std::fs::write(dst, bytes).map_err(|error| os_error(&error, dst).into())
}

/// The reader of a listing's file at an rlocation, as listing.py's reads
/// it (`_reader`, `_runfile`): its path, as a `Path` keeps it, and its
/// bytes; or, of what the lookup or the read raised, its words where it is
/// an OSError, which listing.py takes, else none, which it lets through.
fn reader() -> impl FnMut(&[u8]) -> Result<Read, Unread<Raised>> {
    |rlocation: &[u8]| {
        let unread = |raised: Raised| {
            let words = an_os_error(&raised.class).then(|| raised.words.clone().into_bytes());
            Unread {
                cause: raised,
                words,
            }
        };
        let path = runfile(&words(rlocation)).map_err(unread)?;
        let bytes = bytes_of(&path).map_err(unread)?;
        Ok((path.display().to_string().into_bytes(), bytes))
    }
}

/// What listing.py raised of `failure`: the ValueError of its words, or
/// what the reader raised that isn't an OSError.
fn listing_failure(failure: Failure<Raised>) -> Raised {
    match failure {
        Failure::Value(said)
        | Failure::Unreadable { words: said, .. }
        | Failure::Corrupt { words: said, .. } => Raised::new("ValueError", words(&said)),
        Failure::Raised(raised) => raised,
    }
}

/// The arguments as the crates take them, each a str's code points.
fn coded<'a>(arguments: &'a [&'a str]) -> Vec<&'a [u8]> {
    arguments.iter().map(|a| a.as_bytes()).collect()
}

/// What the target takes of Ledare's estimates of the check's figures on
/// `pdk` (reading.py's `_taken`, `listing.taken`).
fn taken(args: &Arguments, pdk: &str) -> Result<listing::Taken, Raised> {
    listing::taken(
        &coded(&args.all("--declined-estimate")),
        &coded(&args.all("--estimate-override")),
        &coded(&args.all("--estimate-figure")),
        pdk.as_bytes(),
    )
    .map_err(|said| Raised::new("ValueError", words(&said)))
}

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

/// Prints the problems that fail a check, under `heading`.
fn print_problems(out: &mut dyn Write, heading: &str, problems: &[Bytes]) -> Result<(), Raised> {
    if problems.is_empty() {
        return Ok(());
    }
    print(out, &format!("\n{heading}"))?;
    for problem in problems {
        print(out, &format!("  {}", words(problem)))?;
    }
    Ok(())
}

/// The LVS test (`check_lvs`): the report and netgen's, written to the
/// outputs, and LVS's words.
pub fn lvs(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    let report: LvsReport = read_report(args.one("--report"), "LvsReport", |r: &LvsReport| {
        r.cell.as_str()
    })?;
    write_report(&report, "LvsReport", &outputs.join("lvs_report.txtpb"), out)?;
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

/// The undeclared outputs, as report_files.py's `undeclared_outputs` gives
/// them.
pub fn undeclared_outputs() -> Result<PathBuf, Raised> {
    report_files::undeclared_outputs()
        .map(|path| pathlib(path.as_os_str()))
        .map_err(Raised::from)
}
