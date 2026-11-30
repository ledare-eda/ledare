// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Every block's GDS, as drawn and as filled, read by ledare/layout/gds
//! into its values and written from them is the same bytes, so that DRC,
//! LVS, the fill and the extraction would read the same file from it as
//! from gdstk (decisions/layout_library.md, "GDS's records are framed, and
//! its reals converted, by the gdsii crate, ..."); and each passes the crate's check of what those
//! tools would refuse. Its arguments are `--layouts=` the rlocation path of a
//! file that lists every block's layout target, one label a line, as the
//! build's query finds them, then the files' rlocation paths, each block's
//! `<block>_<pdk>_drawn.gds` with its `<block>_<pdk>.gds`: the files must be
//! those of the layouts listed, so that a layout left out of the test's
//! list fails it.

use std::collections::BTreeSet;
use std::process::ExitCode;
use std::time::Instant;

/// The files that the layouts in `listed`, one label a line, such as
/// `//blocks/inverter:inverter_sky130A_layout`, draw: each one's drawn and
/// filled GDS, by its rlocation path, or why a line is no layout's label.
fn layout_files(listed: &str) -> Result<BTreeSet<String>, String> {
    let mut files = BTreeSet::new();
    let repository = ledare_runfiles::own_path("");
    let repository = repository.trim_end_matches('/');
    for label in listed.lines().filter(|line| !line.trim().is_empty()) {
        // A query in an external module can name its targets with their
        // canonical repository; reject a label of another repository.
        let local = label.strip_prefix("//").or_else(|| {
            label
                .strip_prefix('@')?
                .trim_start_matches('@')
                .strip_prefix(repository)?
                .strip_prefix("//")
        });
        let (package, name) = local
            .and_then(|label| label.split_once(':'))
            .and_then(|(package, name)| Some((package, name.strip_suffix("_layout")?)))
            .ok_or_else(|| format!("{label} is not a layout's label"))?;
        files.insert(ledare_runfiles::own_path(&format!(
            "{package}/{name}_drawn.gds"
        )));
        files.insert(ledare_runfiles::own_path(&format!("{package}/{name}.gds")));
    }
    Ok(files)
}

/// What the files given and the files of the layouts that the build has
/// don't share: a layout left out of the test's list, or one listed that
/// the build hasn't.
fn compare(listed: &BTreeSet<String>, given: &BTreeSet<String>) -> Vec<String> {
    listed
        .difference(given)
        .map(|file| format!("{file}: a layout's GDS that the test isn't given; add its layout to _GDS_LAYOUTS in framework_tests/private/BUILD.bazel"))
        .chain(given.difference(listed).map(|file| format!("{file}: given, but of no layout that the build has")))
        .collect()
}

/// Where `written` first differs from `read`, if it does.
fn first_difference(read: &[u8], written: &[u8]) -> Option<usize> {
    read.iter()
        .zip(written)
        .position(|(a, b)| a != b)
        .or_else(|| (read.len() != written.len()).then(|| read.len().min(written.len())))
}

/// What is wrong with the file at `rlocation`, if anything.
fn check(runfiles: &runfiles::Runfiles, rlocation: &str) -> Result<usize, String> {
    let path = runfiles
        .rlocation(rlocation)
        .ok_or_else(|| format!("{rlocation} is not in the runfiles"))?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{rlocation}: {e}"))?;
    let library = gds::read(&bytes).map_err(|e| format!("{rlocation}: {e}"))?;
    let problems: Vec<String> = gds::check(&library)
        .iter()
        .map(|problem| format!("{rlocation}: {problem}"))
        .collect();
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let written = library.write().map_err(|e| format!("{rlocation}: {e}"))?;
    match first_difference(&bytes, &written) {
        None => Ok(bytes.len()),
        Some(at) => Err(format!(
            "{rlocation}: written back, {} bytes where it has {}, differing from byte {at}",
            written.len(),
            bytes.len()
        )),
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let Some(layouts) = args
        .next()
        .and_then(|arg| arg.strip_prefix("--layouts=").map(str::to_owned))
    else {
        eprintln!("usage: gds_round_trip_test --layouts=<rlocation> <rlocation>...");
        return ExitCode::FAILURE;
    };
    let files: Vec<String> = args.collect();
    let listed = runfiles
        .rlocation(&layouts)
        .ok_or_else(|| format!("{layouts} is not in the runfiles"))
        .and_then(|path| std::fs::read_to_string(path).map_err(|e| format!("{layouts}: {e}")))
        .and_then(|text| layout_files(&text));
    let listed = match listed {
        Ok(listed) if !listed.is_empty() => listed,
        Ok(_) => {
            eprintln!("{layouts} lists no layout");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let unshared = compare(&listed, &files.iter().cloned().collect());
    if !unshared.is_empty() {
        for line in &unshared {
            eprintln!("{line}");
        }
        return ExitCode::FAILURE;
    }
    let start = Instant::now();
    let mut bytes = 0;
    let mut failures = Vec::new();
    for file in &files {
        match check(&runfiles, file) {
            Ok(size) => bytes += size,
            Err(failure) => failures.push(failure),
        }
    }
    for failure in &failures {
        eprintln!("{failure}");
    }
    println!(
        "{} of {} files, {bytes} bytes, valid, and read and written back as the same bytes in {:.2?}",
        files.len() - failures.len(),
        files.len(),
        start.elapsed()
    );
    if failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
