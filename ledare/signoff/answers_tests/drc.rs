// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The DRC test, as answers_reading.py's `check_drc` judged its report: by
//! what the target lists for `drc` and for each hazard of the catalogue,
//! under its key, which it tells by the PDK's answers, its descriptor's and
//! its sign-off file's, read by the PDK's name from the program's runfiles
//! as pdk.py's `load` and signoff.py's `load` read them; and by the package
//! guidelines that the block declines.

use std::io::Write;
use std::path::Path;

use answers_reading::{
    DRC, Items, Known, deck_name, describe_antenna, describe_drc_rule, drc_finding, drc_problems,
};
use buffa::{DecodeOptions, Message};
use buffa_descriptor::reflect::DynamicMessage;
use drc_report_rust_proto::ledare::DrcReport;
use exceptions_rust_proto::ledare::GuidelineDeclines;
use listing::Dict;
use pdk_manifest::LoadedManifest;
use pdk_rust_proto::ledare::{DeckRules, Pdk};
use report_rust_proto::ledare::SignoffReport;
use signoff_rust_proto::ledare::{PackageGuidelines, Signoff};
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

/// Converts a manifest load/resolution error into a Python-shaped `Raised`.
fn manifest_raised(error: pdk_manifest::Error) -> Raised {
    match error {
        pdk_manifest::Error::Io(path, io_err) => {
            Raised::from(report_files::os_error(&io_err, &path))
        }
        pdk_manifest::Error::NotFound(words) => Raised::new("FileNotFoundError", words),
        other => Raised::new("ValueError", other.to_string()),
    }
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

/// Decoded PDK catalogue and identity loaded from a `PdkManifest`.
pub struct LoadedCatalogue {
    pub manifest_pdk: String,
    pub descriptor_pdk: String,
    pub catalogue: DynamicMessage,
    pub signoff: Signoff,
    pub has_g13_rules: bool,
}

/// The PDK's whole catalogue of answers, read from the PDK manifest at
/// `manifest_rlocation`: its descriptor's answers and, when the manifest sets
/// `signoff`, its sign-off file, each of its known fields alone, merged, as
/// the descriptor's fields of `DescriptorSignoff` are `Signoff`'s of the same
/// numbers; the PdkError of a sign-off file that answers one of them. Returns
/// `(manifest_pdk, descriptor_pdk, catalogue_bytes, merged_signoff, has_g13_rules)`.
fn load_answers(
    manifest_rlocation: &str,
) -> Result<(String, String, Vec<u8>, Signoff, bool), Raised> {
    let manifest_path = runfile(manifest_rlocation)?;
    let manifest = LoadedManifest::load(&manifest_path).map_err(manifest_raised)?;
    let manifest_pdk = manifest.name().to_owned();
    let descriptor_path = manifest.descriptor_path().map_err(manifest_raised)?;
    let descriptor: Pdk = decoded(&bytes_of(&descriptor_path)?, "Pdk")?;
    let descriptor_pdk = descriptor.name.clone();
    let has_g13_rules = descriptor.layout.as_option().is_some_and(|rules| {
        rules.relaxed_line_width_percent.is_some()
            || rules.relaxed_end_cap_percent.is_some()
            || rules.relaxed_enclosure_percent.is_some()
            || rules.relaxed_space_percent.is_some()
    });
    let file_bytes = match manifest.signoff_path() {
        Ok(signoff_path) => {
            let bytes = known(&bytes_of(&signoff_path)?, "Signoff")?;
            let file: Signoff = decoded(&bytes, "Signoff")?;
            signoff_file::whole(&descriptor, &file)
                .map_err(|raised| Raised::new(&raised.class.traceback(), raised.words))?;
            bytes
        }
        Err(pdk_manifest::Error::MissingField {
            field: "signoff", ..
        }) => Vec::new(),
        Err(error) => return Err(manifest_raised(error)),
    };
    let mut whole = descriptor
        .signoff
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    whole.extend_from_slice(&file_bytes);
    let merged: Signoff = decoded(&whole, "Signoff")?;
    Ok((manifest_pdk, descriptor_pdk, whole, merged, has_g13_rules))
}

#[cfg(test)]
fn answers(manifest_rlocation: &str) -> Result<(Vec<u8>, Signoff), Raised> {
    let (_, _, whole, merged, _) = load_answers(manifest_rlocation)?;
    Ok((whole, merged))
}

/// Copies a DRC input tree and reports failures in the test program's format.
pub fn copytree(src: &Path, dst: &Path) -> Result<(), Raised> {
    cpython_shutil::copytree(src, dst).map_err(Raised::from)
}

/// The rules that KLayout's deck checked, of its report at `lyrdb`, as
/// klayout_report.py's `read_klayout_categories` reads them: the OSError of
/// a file that can't be opened, as ElementTree's `parse` opens it first,
/// then the ParseError of one that isn't such a report.
pub fn checked_rules(lyrdb: &Path) -> Result<Vec<String>, Raised> {
    bytes_of(lyrdb)?;
    klayout_report::read_categories(lyrdb)
        .map_err(|why| Raised::new("xml.etree.ElementTree.ParseError", why))
}

/// Whether the file at `path` exists.
pub fn exists(path: &Path) -> Result<bool, Raised> {
    report_files::exists(path).map_err(Raised::from)
}

/// Reads a `DrcReport` from runfiles using the answers program's descriptors.
pub fn read_drc_report(rlocation: &str) -> Result<DrcReport, Raised> {
    read_report(DESCRIPTORS, rlocation, "DrcReport", |r: &DrcReport| {
        r.cell.as_str()
    })
}

/// Writes `report` as textproto to `path` using the answers program's descriptors.
pub fn write_drc_report(
    report: &DrcReport,
    path: &Path,
    out: &mut dyn Write,
) -> Result<(), Raised> {
    write_report(DESCRIPTORS, report, "DrcReport", path, out)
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

/// Loads the PDK's whole catalogue of answers along with its manifest and
/// descriptor PDK names.
pub fn load_catalogue(manifest_rlocation: &str) -> Result<LoadedCatalogue, Raised> {
    let (manifest_pdk, descriptor_pdk, catalogue_bytes, signoff, has_g13_rules) =
        load_answers(manifest_rlocation)?;
    let catalogue = catalogue::read(&catalogue_bytes).ok_or_else(|| {
        Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.Signoff'",
        )
    })?;
    Ok(LoadedCatalogue {
        manifest_pdk,
        descriptor_pdk,
        catalogue,
        signoff,
        has_g13_rules,
    })
}

/// The PDK's whole catalogue of answers, of `pdk` (`answers`), as the
/// catalogue's crate reads it, and as a message.
pub fn catalogue_of(manifest_rlocation: &str) -> Result<(DynamicMessage, Signoff), Raised> {
    let loaded = load_catalogue(manifest_rlocation)?;
    Ok((loaded.catalogue, loaded.signoff))
}

/// What the target lists of `checks`, of extracted `--listed` arguments, as
/// listing.py's `listed` reads them, by key, then item.
pub fn known_from(listed_arguments: &[&str], checks: &[&str]) -> Result<Known, Raised> {
    let mut read = reader();
    let (entries, _) =
        listing::listed(listed_arguments, checks, &mut read).map_err(listing_failure)?;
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

/// What the target lists of `checks`, of the `--listed` arguments, as
/// listing.py's `listed` reads them, by key, then item.
pub(crate) fn known_of(args: &Arguments, checks: &[&str]) -> Result<Known, Raised> {
    known_from(&args.all("--listed"), checks)
}

/// Prints a `DrcReport`'s deck and rule lines to `out`.
///
/// When `filter_key` is `None` (today's `answers_reading drc`), streams the
/// header, each deck, and each rule directly to `out` in original order without
/// summing rule counts, so malformed reports with unknown later deck kinds or
/// overflowing rule counts preserve legacy behavior verbatim. When `Some(key)`
/// (`signoff_judge`), accumulates filtered rule totals in `i128` and prints
/// only the rules owned by `key`.
pub fn print_drc_rules(
    report: &DrcReport,
    decked: &[(&str, DeckRules)],
    listed: &Known,
    filter_key: Option<&str>,
    has_lyrdb: bool,
    out: &mut dyn Write,
) -> Result<(), Raised> {
    let Some(key) = filter_key else {
        print(
            out,
            &format!(
                "DRC of {} on {}: {} violation(s)",
                report.cell, report.pdk, report.violations
            ),
        )?;
        for deck in &report.decks {
            let kind = deck_name(deck.kind.to_i32()).map_err(answers_raised)?;
            let mut named = vec![kind, deck.deck.as_str()];
            named.extend(deck.options.iter().map(String::as_str));
            print(out, &format!("  {}: {}", named.join(" "), deck.violations))?;
            for rule in &deck.rules {
                let finding = drc_finding(decked, deck, rule).map_err(answers_raised)?;
                let said = describe_drc_rule(finding.key, finding.item, rule, listed);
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
        if report.violations != 0 && has_lyrdb {
            print(
                out,
                "Where each violation is: drc/drc.lyrdb in the test's outputs",
            )?;
        }
        return Ok(());
    };

    let mut entry_violations: i128 = 0;
    let mut decks_out: Vec<(String, Vec<String>)> = Vec::new();
    for deck in &report.decks {
        let kind = deck_name(deck.kind.to_i32()).map_err(answers_raised)?;
        let mut named = vec![kind, deck.deck.as_str()];
        named.extend(deck.options.iter().map(String::as_str));
        let mut deck_lines = Vec::new();
        let mut deck_violations: i128 = 0;
        for rule in &deck.rules {
            let finding = drc_finding(decked, deck, rule).map_err(answers_raised)?;
            if finding.key != key {
                continue;
            }
            deck_violations += i128::from(rule.violations);
            entry_violations += i128::from(rule.violations);
            let said = describe_drc_rule(finding.key, finding.item, rule, listed);
            deck_lines.push(format!("    {said}"));
            for violation in &deck.antennas {
                if rule.description
                    == format!("Antenna violation detected at plane {}", violation.plane)
                {
                    deck_lines.push(format!("            {}", describe_antenna(violation)));
                }
            }
        }
        if key == DRC || !deck_lines.is_empty() {
            decks_out.push((
                format!("  {}: {deck_violations}", named.join(" ")),
                deck_lines,
            ));
        }
    }
    let subject = if key == DRC { "DRC" } else { key };
    print(
        out,
        &format!(
            "{subject} of {} on {}: {entry_violations} violation(s)",
            report.cell, report.pdk
        ),
    )?;
    for (deck_header, lines) in &decks_out {
        print(out, deck_header)?;
        for line in lines {
            print(out, line)?;
        }
    }
    if entry_violations != 0 && has_lyrdb {
        print(
            out,
            "Where each violation is: drc/drc.lyrdb in the test's outputs",
        )?;
    }
    Ok(())
}

/// Evaluates package-deck guideline problems for a `DrcReport`.
pub fn drc_guideline_problems(
    report: &DrcReport,
    package: &PackageGuidelines,
    listed_guideline_paths: &[&str],
    signoff_report: Option<&str>,
) -> Result<Vec<String>, Raised> {
    let matched: Vec<&str> = package
        .matched_cuts
        .iter()
        .map(|item| item.guideline.as_str())
        .collect();
    let accepted = listed_declines(listed_guideline_paths)?;
    let mut judged = matched.clone();
    judged.extend(package.redundant_cuts.iter().map(String::as_str));
    let signoff: Option<SignoffReport> = match signoff_report.filter(|s| !s.is_empty()) {
        None => None,
        Some(path) => Some(read_report(
            DESCRIPTORS,
            path,
            "SignoffReport",
            |r: &SignoffReport| r.cell.as_str(),
        )?),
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
    guidelines::problems(
        report,
        &pinned,
        guidelines::Package {
            judged: &judged,
            matched: &matched,
            relaxed_widths: &relaxed,
            end_pads: &pads,
        },
        signoff.as_ref(),
    )
    .map_err(|said| Raised::new("ValueError", said))
}

/// The DRC test (`check_drc`): the report that its action wrote, by what
/// the target lists for `drc` and for each hazard of the catalogue, each
/// under its key, and by the package guidelines that it declines.
pub fn drc(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    let report = read_drc_report(args.one("--report"))?;
    let (catalogue, whole) = catalogue_of(args.one("--pdk-manifest"))?;
    let mut checks: Vec<&str> = vec![DRC];
    checks.extend(
        catalogue::hazards(&catalogue)
            .iter()
            .map(|(hazard, _)| *hazard),
    );
    let listed = known_of(args, &checks)?;
    write_drc_report(&report, &outputs.join("drc_report.txtpb"), out)?;
    copytree(&runfile(args.one("--files"))?, &outputs.join("drc"))?;
    let lyrdb = outputs.join("drc").join("drc.lyrdb");
    let held = exists(&lyrdb)?;
    let checked = if held {
        checked_rules(&lyrdb)?
    } else {
        Vec::new()
    };
    let decked = catalogue::decked(&catalogue);
    print_drc_rules(&report, &decked, &listed, None, held, out)?;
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
    let signoff_report = args.one("--signoff-report");
    problems.extend(drc_guideline_problems(
        &report,
        &package,
        &args.all("--listed-guidelines"),
        (!signoff_report.is_empty()).then_some(signoff_report),
    )?);
    if !problems.is_empty() {
        print(out, "\nThe DRC check fails:")?;
        for problem in &problems {
            print(out, &format!("  {problem}"))?;
        }
    }
    Ok(problems.is_empty())
}

/// What the answers' crate raised, as the Python raised it.
pub fn answers_raised(raised: answers_reading::Raised) -> Raised {
    Raised::new(raised.class, raised.words)
}
