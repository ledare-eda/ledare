// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The DRC test, as answers_reading.py's `check_drc` judged its report: by
//! what the target lists for `drc` and for each hazard of the catalogue,
//! under its key, which it tells by the PDK's answers, its descriptor's and
//! its sign-off file's, read by the PDK's name from the program's runfiles
//! as pdk.py's `load` and signoff.py's `load` read them; and by the package
//! guidelines that the block declines.

use std::io::Write;
use std::path::{Path, PathBuf};

use answers_reading::{
    DRC, Items, Known, deck_name, describe_antenna, describe_drc_rule, drc_finding, drc_problems,
};
use buffa::{DecodeOptions, Message};
use buffa_descriptor::reflect::DynamicMessage;
use drc_report_rust_proto::ledare::DrcReport;
use exceptions_rust_proto::ledare::GuidelineDeclines;
use listing::Dict;
use pdk_rust_proto::ledare::Pdk;
use report_rust_proto::ledare::SignoffReport;
use signoff_rust_proto::ledare::Signoff;
use tests_program::command::Arguments;
use tests_program::files::{
    Raised, an_os_error, bytes_of, listing_failure, print, read_report, reader, runfile,
    write_report,
};

#[cfg(test)]
#[path = "drc_tests.rs"]
mod tests;

/// The descriptors of the reports that the program writes, of their files
/// and of those that they import, which it writes them by.
pub(crate) static DESCRIPTORS: &[u8] = include_bytes!(env!("ANSWERS_REPORT_DESCRIPTORS"));

/// A file of the program's runfiles that a PDK's name names, refused in
/// `missing`'s words where the runfiles don't hold it, as pdk.py and
/// signoff.py refused theirs.
fn pdk_file(rlocation: &str, missing: String) -> Result<PathBuf, Raised> {
    runfile(rlocation).map_err(|raised| {
        if raised.class == "FileNotFoundError"
            && raised.words == format!("{rlocation} is not in the runfiles")
        {
            Raised::new("FileNotFoundError", missing)
        } else {
            raised
        }
    })
}

/// The DecodeError of bytes that aren't a `ledare.<name>`, in protobuf's
/// words.
fn undecoded(name: &str) -> Raised {
    Raised::new(
        "google.protobuf.message.DecodeError",
        format!("Error parsing message with type 'ledare.{name}'"),
    )
}

/// The known fields of `bytes`, a `ledare.<name>`, as Python's protobuf
/// reads them (`report_files::known_fields`), so that no field of another
/// number or wire type than its own reaches what reads them; the
/// DecodeError where upb refuses them.
fn known(bytes: &[u8], name: &str) -> Result<Vec<u8>, Raised> {
    report_files::known_fields(DESCRIPTORS, &format!("ledare.{name}"), bytes)
        .map_err(|_| undecoded(name))
}

/// A message of `bytes`, a `ledare.<name>`, of its known fields alone
/// (`known`), as Python's protobuf reads it; the DecodeError where it
/// refuses them.
fn decoded<M: Message + Default>(bytes: &[u8], name: &str) -> Result<M, Raised> {
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&known(bytes, name)?)
        .map_err(|_| undecoded(name))
}

/// The PDK's whole catalogue of answers, as signoff.py's `load` gives it
/// of `pdk.load(name)`: its descriptor's answers, `ledare/pdk/
/// <name>.binpb`, and the sign-off file of the name that the descriptor
/// gives (`pdk.name`), `<its name>_signoff.binpb`, each of its known fields
/// alone, merged, as the descriptor's fields of `DescriptorSignoff` are
/// `Signoff`'s of the same numbers; the PdkError of a sign-off file that
/// answers one of them. The catalogue's bytes, which catalogue.rs reads,
/// and its message.
fn answers(name: &str) -> Result<(Vec<u8>, Signoff), Raised> {
    let path = ledare_runfiles::own_path(&format!("ledare/pdk/{name}.binpb"));
    let missing = format!("{path} is not in the runfiles; is the PDK a dependency?");
    let descriptor: Pdk = decoded(&bytes_of(&pdk_file(&path, missing)?)?, "Pdk")?;
    let name = descriptor.name.as_str();
    let path = ledare_runfiles::own_path(&format!("ledare/pdk/{name}_signoff.binpb"));
    let missing = format!(
        "{path}, compiled from ledare/pdk/{name}_signoff.txtpb, is not in the runfiles; \
         {name}'s sign-off file is //ledare/pdk:{name}_signoff's"
    );
    let file_bytes = known(&bytes_of(&pdk_file(&path, missing)?)?, "Signoff")?;
    let file: Signoff = decoded(&file_bytes, "Signoff")?;
    signoff_file::whole(&descriptor, &file)
        .map_err(|raised| Raised::new(&raised.class.traceback(), raised.words))?;
    let mut whole = descriptor
        .signoff
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    whole.extend_from_slice(&file_bytes);
    let merged: Signoff = decoded(&whole, "Signoff")?;
    Ok((whole, merged))
}

/// Copies a DRC input tree and reports failures in the test program's format.
fn copytree(src: &Path, dst: &Path) -> Result<(), Raised> {
    cpython_shutil::copytree(src, dst).map_err(Raised::from)
}

/// The rules that KLayout's deck checked, of its report at `lyrdb`, as
/// klayout_report.py's `read_klayout_categories` reads them: the OSError of
/// a file that can't be opened, as ElementTree's `parse` opens it first,
/// then the ParseError of one that isn't such a report.
fn checked_rules(lyrdb: &Path) -> Result<Vec<String>, Raised> {
    bytes_of(lyrdb)?;
    klayout_report::read_categories(lyrdb)
        .map_err(|why| Raised::new("xml.etree.ElementTree.ParseError", why))
}

/// Whether the file at `path` exists.
fn exists(path: &Path) -> Result<bool, Raised> {
    report_files::exists(path).map_err(Raised::from)
}

/// The package guidelines that the block declines, of its extracted
/// `GuidelineDeclines` files (guidelines.py's `listed_declines`): by
/// guideline, its outputs' counts and why, the ValueError of a file that
/// can't be read or doesn't decode, and of the crate's refusal.
fn listed_declines(paths: &[&str]) -> Result<Vec<guidelines::Decline>, Raised> {
    let mut found: Vec<guidelines::Decline> = Vec::new();
    for path in paths {
        let unread = |raised: Raised| {
            if an_os_error(&raised.class) {
                Raised::new(
                    "ValueError",
                    format!(
                        "cannot read GuidelineDeclines from {path}: {}",
                        raised.words
                    ),
                )
            } else {
                raised
            }
        };
        let resolved = runfile(path).map_err(unread)?;
        let raw = bytes_of(&resolved).map_err(unread)?;
        let message: GuidelineDeclines = decoded(&raw, "GuidelineDeclines").map_err(|e| {
            Raised::new(
                "ValueError",
                format!(
                    "corrupt GuidelineDeclines in {}: {}",
                    resolved.display(),
                    e.words
                ),
            )
        })?;
        let earlier: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
        let read = guidelines::declines(path, &message.declines, &earlier)
            .map_err(|said| Raised::new("ValueError", said))?;
        // Each new: the crate refuses a guideline that an earlier file
        // declines, where guidelines.py's dict would have taken it again.
        found.extend(read);
    }
    Ok(found)
}

/// The DRC test (`check_drc`): the report that its action wrote, by what
/// the target lists for `drc` and for each hazard of the catalogue, each
/// under its key, and by the package guidelines that it declines.
/// The PDK's whole catalogue of answers, of `pdk` (`answers`), as the
/// catalogue's crate reads it, and as a message.
pub(crate) fn catalogue_of(pdk: &str) -> Result<(DynamicMessage, Signoff), Raised> {
    let (catalogue_bytes, whole) = answers(pdk)?;
    let catalogue = catalogue::read(&catalogue_bytes).ok_or_else(|| {
        Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.Signoff'",
        )
    })?;
    Ok((catalogue, whole))
}

/// What the target lists of `checks`, of the `--listed` arguments, as
/// listing.py's `listed` reads them, by key, then item.
pub(crate) fn known_of(args: &Arguments, checks: &[&str]) -> Result<Known, Raised> {
    let listed_arguments = args.all("--listed");
    let mut read = reader();
    let (entries, _) =
        listing::listed(&listed_arguments, checks, &mut read).map_err(listing_failure)?;
    // Each key's items, as `{key: items ... if items}` keeps them: a key of
    // none reads as one that isn't listed, so it is kept as it is.
    let mut listed: Known = Dict::new();
    for (key, items) in &entries.items {
        let mut kept: Items = Dict::new();
        for (item, entry) in &items.items {
            kept.set(item, (entry.why.clone(), entry.at_most));
        }
        listed.set(key, kept);
    }
    Ok(listed)
}

pub fn drc(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    let report: DrcReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "DrcReport",
        |r: &DrcReport| r.cell.as_str(),
    )?;
    let (catalogue, whole) = catalogue_of(&report.pdk)?;
    let mut checks: Vec<&str> = vec![DRC];
    checks.extend(
        catalogue::hazards(&catalogue)
            .iter()
            .map(|(hazard, _)| *hazard),
    );
    let listed = known_of(args, &checks)?;
    write_report(
        DESCRIPTORS,
        &report,
        "DrcReport",
        &outputs.join("drc_report.txtpb"),
        out,
    )?;
    copytree(&runfile(args.one("--files"))?, &outputs.join("drc"))?;
    let lyrdb = outputs.join("drc").join("drc.lyrdb");
    let held = exists(&lyrdb)?;
    let checked = if held {
        checked_rules(&lyrdb)?
    } else {
        Vec::new()
    };
    print(
        out,
        &format!(
            "DRC of {} on {}: {} violation(s)",
            report.cell, report.pdk, report.violations
        ),
    )?;
    let decked = catalogue::decked(&catalogue);
    for deck in &report.decks {
        let kind = deck_name(deck.kind.to_i32()).map_err(answers_raised)?;
        let mut named = vec![kind, deck.deck.as_str()];
        named.extend(deck.options.iter().map(String::as_str));
        print(out, &format!("  {}: {}", named.join(" "), deck.violations))?;
        for rule in &deck.rules {
            let finding = drc_finding(&decked, deck, rule).map_err(answers_raised)?;
            let said = describe_drc_rule(finding.key, finding.item, rule, &listed);
            print(out, &format!("    {said}"))?;
            // Magic's antenna check's, under the rule of their plane.
            for violation in &deck.antennas {
                if rule.description
                    == format!("Antenna violation detected at plane {}", violation.plane)
                {
                    print(out, &format!("            {}", describe_antenna(violation)))?;
                }
            }
        }
    }
    if report.violations != 0 && held {
        print(
            out,
            "Where each violation is: drc/drc.lyrdb in the test's outputs",
        )?;
    }
    let checked: Vec<&str> = checked.iter().map(String::as_str).collect();
    let mut problems: Vec<String> = drc_problems(&report, &decked, &listed, &checked)
        .map_err(answers_raised)?
        .into_iter()
        .flat_map(|(_, found)| found)
        .collect();
    // The package's guideline IDs that Ledare's checks judge, the PDK's.
    let package = whole
        .package_guidelines
        .as_option()
        .cloned()
        .unwrap_or_default();
    let matched: Vec<&str> = package
        .matched_cuts
        .iter()
        .map(|item| item.guideline.as_str())
        .collect();
    let accepted = listed_declines(&args.all("--listed-guidelines"))?;
    let mut judged = matched.clone();
    judged.extend(package.redundant_cuts.iter().map(String::as_str));
    let signoff_report = args.one("--signoff-report");
    let signoff: Option<SignoffReport> = if signoff_report.is_empty() {
        None
    } else {
        Some(read_report(
            DESCRIPTORS,
            signoff_report,
            "SignoffReport",
            |r: &SignoffReport| r.cell.as_str(),
        )?)
    };
    let pinned: Vec<guidelines::Pinned<'_>> = accepted
        .iter()
        .map(|(name, counts, _)| {
            (
                name.as_str(),
                counts
                    .iter()
                    .map(|(output, count)| (output.as_str(), i64::from(*count)))
                    .collect(),
            )
        })
        .collect();
    let relaxed: Vec<&str> = package.relaxed_widths.iter().map(String::as_str).collect();
    let pads: Vec<&str> = package.end_pads.iter().map(String::as_str).collect();
    problems.extend(
        guidelines::problems(
            &report,
            &pinned,
            guidelines::Package {
                judged: &judged,
                matched: &matched,
                relaxed_widths: &relaxed,
                end_pads: &pads,
            },
            signoff.as_ref(),
        )
        .map_err(|said| Raised::new("ValueError", said))?,
    );
    if !problems.is_empty() {
        print(out, "\nThe DRC check fails:")?;
        for problem in &problems {
            print(out, &format!("  {problem}"))?;
        }
    }
    Ok(problems.is_empty())
}

/// What the answers' crate raised, as the Python raised it.
pub(crate) fn answers_raised(raised: answers_reading::Raised) -> Raised {
    Raised::new(raised.class, raised.words)
}
