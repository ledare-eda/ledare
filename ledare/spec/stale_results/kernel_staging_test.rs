// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The name of the directory that the kernel (ledare/toolbox/ngspice/solver)
//! writes a session in, as the kernel's binary takes it, has the form that
//! the removal of stale results spares (`is_staging`), and the removal spares
//! a directory of that name in a results' directory: so that this fails where
//! either changes apart from the other.
//!
//! The kernel says the directory's path where it can't tell the session's
//! directory from it, after it made it: the stand-in for ngspice makes the
//! session's directory, which the kernel checked to be absent before it ran
//! ngspice, a symlink to itself, which resolves to nothing.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use buffa::{EnumValue, Message};
use request_rust_proto::ledare::toolbox::ngspice::{
    Analysis, Output, SessionRequest, Table, output,
};
use stale_results::{is_staging, remove_stale};

/// ngspice's stand-in: it makes the session's directory a symlink to
/// itself, then states an operating point that aborted of E_ITERLIM (103)
/// and a write that found nothing to write, and exits 1 after ngspice's
/// words of a batch whose last analysis aborted.
const STAND_IN: &str = r#"#!/bin/sh
ln -s "$TARGET" "$TARGET"
cat >&2 <<'END'
ledare-status: op started
ledare-status: op aborted 103
Error during 'write': no writable vector found.
ledare-status: end
Error: incomplete or empty netlist
       or no ".plot", ".print", or ".fourier" lines in batch mode;
no simulations run!
END
exit 1
"#;

/// The kernel's binary, in the test's runfiles.
fn kernel() -> PathBuf {
    let path = std::env::var("KERNEL_RLOCATION").expect("KERNEL_RLOCATION");
    runfiles::Runfiles::create()
        .expect("the test's runfiles")
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// The test's temporary directory, which holds the results' directory, as
/// `bazel-out` holds one.
fn tmp_root() -> PathBuf {
    std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from)
}

fn names(directory: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(directory)
        .expect("list the directory")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();
    found
}

#[test]
fn the_directory_that_the_kernel_writes_a_session_in_is_one_that_the_removal_spares() {
    let directory = tmp_root().join("kernel_staging");
    let _ = fs::remove_dir_all(&directory);
    let results = directory.join("results");
    fs::create_dir_all(&results).expect("make the results' directory");
    let digest = "0e79b72c";
    let target = results.join(digest);
    let ngspice = directory.join("ngspice");
    // The stand-in states that the request's one analysis, an operating
    // point, aborted of an iteration limit and wrote nothing, as ngspice
    // does, so that the kernel records it and goes on to publish the
    // session, where it finds the symlink.
    fs::write(&ngspice, STAND_IN).expect("write the stand-in");
    fs::set_permissions(&ngspice, fs::Permissions::from_mode(0o755)).expect("make it runnable");
    let request = directory.join("request.binpb");
    let given = SessionRequest {
        deck: "* deck\n".to_string(),
        outputs: vec![Output {
            name: "0_0.raw".to_string(),
            kind: EnumValue::from(output::Kind::PLOT),
            plot_prefix: "operating point".to_string(),
            role: "op".to_string(),
            result: "0_0.arrow".to_string(),
            ..Output::default()
        }],
        tables: vec![Table::default()],
        analyses: vec![Analysis {
            command: "op".to_string(),
            plots: vec![0],
            ..Analysis::default()
        }],
        ..SessionRequest::default()
    };
    fs::write(&request, given.encode_to_vec()).expect("write the request");
    let argument = |flag: &str, path: &Path| format!("--{flag}={}", path.display());
    let ran = Command::new(kernel())
        .arg(argument("request", &request))
        .arg(argument("output", &target.join("session.binpb")))
        .arg(argument("plot", &target.join("0_0.arrow")))
        .arg(argument("model-root", &directory))
        .arg(argument("ngspice", &ngspice))
        .arg(argument("env=TARGET", &target))
        .arg("--env=PATH=/usr/bin:/bin")
        .arg("--timeout-s=60")
        .stdin(Stdio::null())
        .output()
        .expect("run the kernel");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(ran.status.code(), Some(4), "{said}");
    let staging = said
        .strip_prefix(&format!("can't tell {} from ", target.display()))
        .and_then(|rest| rest.split_once(", the directory that the kernel writes the session in: "))
        .map(|(path, _)| PathBuf::from(path))
        .unwrap_or_else(|| panic!("the kernel named no directory that it writes in: {said}"));
    assert_eq!(staging.parent(), Some(results.as_path()), "{said}");
    let name = staging.file_name().expect("a name").to_os_string();
    assert!(
        is_staging(&name),
        "{name:?} isn't of the form that the removal spares"
    );
    // The kernel removed it, and left the session's directory as the
    // stand-in made it.
    assert_eq!(names(&results), [digest]);
    fs::remove_file(&target).expect("remove the stand-in's symlink");

    // A directory of that name, as a killed kernel leaves, beside a current
    // session and a stale one: the removal spares it.
    for session in [digest, "stale"] {
        fs::create_dir(results.join(session)).expect("make a session's directory");
        fs::write(results.join(session).join("session.binpb"), b"").expect("write a result");
    }
    fs::create_dir(&staging).expect("make the kernel's directory");
    fs::write(staging.join("0_0.arrow"), b"").expect("write a plot");
    let removal = remove_stale(
        &tmp_root(),
        &results,
        format!("bazel-out/cfg/bin/pkg/pool/requests_0/{digest}.binpb\n").as_bytes(),
    );
    assert_eq!(removal.removed, ["stale"]);
    let mut kept = vec![digest.to_string(), name.to_string_lossy().into_owned()];
    kept.sort();
    assert_eq!(names(&results), kept);
    fs::remove_dir_all(&directory).expect("remove the test's directory");
}
