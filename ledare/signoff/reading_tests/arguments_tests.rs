// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a block's arguments say, as listing.py reads them: each kind in
//! the order of its arguments, listing's refusals, and the mode's file.

use std::ffi::OsString;

use buffa::DecodeOptions;
use exceptions_rust_proto::ledare::{
    CheckExceptions, EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateOverride,
    ExtractedTransientFigure, TransientFigures,
};

use super::*;

/// A file of an extraction's `EstimateReasons`, `name` in the test's
/// directory, of `declined` and `overridden`, each an estimate and why.
fn reasons_file(
    name: &str,
    declined: &[(&str, &str)],
    overridden: &[(&str, &str)],
) -> std::path::PathBuf {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let path = root.join(name);
    std::fs::write(
        &path,
        EstimateReasons {
            declined: declined
                .iter()
                .map(|&(estimate, why)| ExtractedEstimateDecline {
                    estimate: estimate.into(),
                    why: why.into(),
                    ..Default::default()
                })
                .collect(),
            overridden: overridden
                .iter()
                .map(|&(estimate, why)| ExtractedEstimateOverride {
                    estimate: estimate.into(),
                    why: why.into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    path
}

fn parsed(argv: &[&str]) -> Result<ListingArguments, Refused> {
    let mut all: Vec<String> = vec![COMMAND.to_string(), "--out=x".to_string()];
    all.extend(argv.iter().map(|a| a.to_string()));
    read(&tests_program::command::parse(crate::PROG, ARGUMENTS, &all).unwrap())
}

/// The declines and the overrides, by PDK, and the figures, each in its
/// files' order, and listing.rs's refusal of an argument that isn't one.
#[test]
fn the_estimates_and_figures_are_listing_s() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let at = root.join("arguments_figures");
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(&at).unwrap();
    let tf_path = at.join("gf_figures.binpb");
    std::fs::write(
        &tf_path,
        TransientFigures {
            figures: vec![
                ExtractedTransientFigure {
                    device_class: "io".into(),
                    peak: 1.5,
                    duty: 0.25,
                    why: "the pads|ring".into(),
                    ..Default::default()
                },
                ExtractedTransientFigure {
                    device_class: "core".into(),
                    peak: 1.1,
                    duty: 0.05,
                    why: "w".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let tf_arg = format!("--transient-figures=gf|{}", tf_path.display());
    let gf = reasons_file(
        "gf_reasons.binpb",
        &[("b", "why b"), ("a", "why a")],
        &[("e", "ours")],
    );
    let sky = reasons_file("sky_reasons.binpb", &[], &[("e", "theirs")]);
    let found = parsed(&[
        &format!("--estimates=gf|{}", gf.display()),
        &format!("--estimates=sky|{}", sky.display()),
        &tf_arg,
    ])
    .unwrap();
    let declined: Vec<(&str, &str, &str)> = found
        .declined
        .iter()
        .map(|d| (d.pdk.as_str(), d.estimate.as_str(), d.why.as_str()))
        .collect();
    assert_eq!(declined, [("gf", "b", "why b"), ("gf", "a", "why a")]);
    let overridden: Vec<(&str, &str, &str)> = found
        .overridden
        .iter()
        .map(|o| (o.pdk.as_str(), o.estimate.as_str(), o.why.as_str()))
        .collect();
    assert_eq!(overridden, [("gf", "e", "ours"), ("sky", "e", "theirs")]);
    let figures: Vec<(&str, f64, &str)> = found
        .transient_figures
        .iter()
        .map(|f| (f.device_class.as_str(), f.peak, f.why.as_str()))
        .collect();
    assert_eq!(figures, [("io", 1.5, "the pads|ring"), ("core", 1.1, "w")]);
    assert_eq!(
        parsed(&["--transient-figures=gf"]).unwrap_err().class,
        "ValueError"
    );
    assert_eq!(
        parsed(&["--estimates=nobar"]).unwrap_err().class,
        "ValueError"
    );
}

/// The opt-outs of a block's listings and its children's, of the checks
/// named, and listing.py's ValueError of a listing that the runfiles don't
/// hold.
#[test]
fn the_opt_outs_are_listing_s() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let at = root.join("arguments_opt_outs");
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(&at).unwrap();
    let opted = CheckExceptions {
        check: "electromigration".into(),
        unchecked_why: Some("no layout".into()),
        ..Default::default()
    };
    let path = at.join("listing.binpb");
    std::fs::write(&path, opted.encode_to_vec()).unwrap();
    let listing = path.display().to_string();
    let found = parsed(&[
        "--check=electromigration",
        &format!("--listed=electromigration|{listing}"),
        &format!("--listed-child=//a:b|electromigration|{listing}"),
    ])
    .unwrap();
    let own: Vec<(&str, &str)> = found
        .opted_out
        .iter()
        .map(|o| (o.check.as_str(), o.why.as_str()))
        .collect();
    assert_eq!(own, [("electromigration", "no layout")]);
    let children: Vec<(&str, &str, &str)> = found
        .child_opted_out
        .iter()
        .map(|o| (o.target.as_str(), o.check.as_str(), o.why.as_str()))
        .collect();
    assert_eq!(children, [("//a:b", "electromigration", "no layout")]);
    assert_eq!(
        parsed(&[
            "--check=electromigration",
            "--listed=electromigration|_main/no/listing"
        ])
        .unwrap_err(),
        Refused {
            class: "ValueError".into(),
            words: "cannot read CheckExceptions for electromigration from _main/no/listing: \
                    _main/no/listing is not in the runfiles"
                .into(),
            cause: Some(Cause::of(Raised::new(
                "FileNotFoundError",
                "_main/no/listing is not in the runfiles"
            ))),
        }
    );
    // A child's listing that doesn't decode, from protobuf's DecodeError.
    let corrupt = at.join("corrupt.binpb");
    std::fs::write(&corrupt, b"\x0a\xff").unwrap();
    let refused = parsed(&[
        "--check=electromigration",
        &format!(
            "--listed-child=//a:b|electromigration|{}",
            corrupt.display()
        ),
    ])
    .unwrap_err();
    assert!(
        refused
            .words
            .starts_with("corrupt CheckExceptions for electromigration in "),
        "{refused:?}"
    );
    let cause = refused.cause.expect("its cause");
    assert_eq!(cause.class, "google.protobuf.message.DecodeError");
    assert!(refused.words.ends_with(&format!(": {}", cause.words)));
}

/// The mode writes what it reads to `--out`, printing nothing.
#[test]
fn the_mode_writes_its_file() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let out = root.join("arguments.binpb");
    let reasons = reasons_file("writes_reasons.binpb", &[("e", "why")], &[]);
    let argv: Vec<OsString> = [
        "arguments".to_string(),
        format!("--out={}", out.display()),
        format!("--estimates=gf|{}", reasons.display()),
    ]
    .iter()
    .map(OsString::from)
    .collect();
    let ended = crate::run(&argv);
    assert_eq!(
        (ended.status, ended.stdout.len(), ended.stderr.len()),
        (0, 0, 0)
    );
    let found: ListingArguments = DecodeOptions::new()
        .decode_from_slice(&std::fs::read(&out).unwrap())
        .unwrap();
    assert_eq!(found.declined[0].estimate, "e");
}

/// The arguments of a file, `--in`: of any length and of a NUL, and what
/// reading the file raised.
#[test]
fn the_arguments_of_a_file() {
    use listing_arguments_rust_proto::ledare::GivenArgument;
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let file = root.join("given.binpb");
    let long = "x".repeat(200_000);
    let given = |option: &str, value: &str| GivenArgument {
        option: option.into(),
        value: value.into(),
        ..Default::default()
    };
    let reasons = reasons_file(
        "given_reasons.binpb",
        &[("e", &long), ("f", "a\0b\nc")],
        &[],
    );
    let written = GivenArguments {
        arguments: vec![given("--estimates", &format!("gf|{}", reasons.display()))],
        ..Default::default()
    };
    std::fs::write(&file, written.encode_to_vec()).unwrap();
    let read_of = |file: &std::path::Path| {
        read(
            &tests_program::command::parse(
                crate::PROG,
                ARGUMENTS,
                &[
                    COMMAND.to_string(),
                    "--out=x".into(),
                    format!("--in={}", file.display()),
                ],
            )
            .unwrap(),
        )
    };
    let found = read_of(&file).unwrap();
    let whys: Vec<&str> = found.declined.iter().map(|d| d.why.as_str()).collect();
    assert_eq!(whys, [long.as_str(), "a\0b\nc"]);
    // A file that isn't there, and one that isn't one.
    let missing = root.join("no_such.binpb");
    assert_eq!(read_of(&missing).unwrap_err().class, "FileNotFoundError");
    let corrupt = root.join("given_corrupt.binpb");
    std::fs::write(&corrupt, b"\x0a\xff").unwrap();
    assert_eq!(
        read_of(&corrupt).unwrap_err(),
        Refused::of(Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.GivenArguments'"
        ))
    );
}

/// A listing that is a directory, refused from its read's OSError in Rust's
/// wording under its matching Python class.
#[test]
fn a_listing_s_os_error_has_its_fields() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let directory = root.join("listing_directory");
    std::fs::create_dir_all(&directory).unwrap();
    let refused = parsed(&[
        "--check=electromigration",
        &format!("--listed=electromigration|{}", directory.display()),
    ])
    .unwrap_err();
    let cause = refused.cause.expect("its cause");
    assert_eq!(cause.class.as_str(), "IsADirectoryError");
    assert_eq!(
        cause.words,
        format!("{}: Is a directory (os error 21)", directory.display())
    );
}

/// A refusal written to `--out`, of whatever lines, with what listing.py
/// raised it from, as well as raised.
#[test]
fn the_mode_writes_its_refusal() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let out = root.join("refused.binpb");
    let run = |given: &[&str]| {
        let mut argv = vec![
            OsString::from("arguments"),
            OsString::from(format!("--out={}", out.display())),
        ];
        argv.extend(given.iter().map(OsString::from));
        let ended = crate::run(&argv);
        let found: ListingArguments = DecodeOptions::new()
            .decode_from_slice(&std::fs::read(&out).unwrap())
            .unwrap();
        (ended, found)
    };
    let (ended, found) = run(&["--estimates=a\r\nb"]);
    let words = "--estimates=a\r\nb isn't <pdk>|<rlocation>";
    assert_eq!(ended.status, 1);
    assert_eq!(
        String::from_utf8(ended.stderr).unwrap(),
        format!("ValueError: {words}\n")
    );
    assert_eq!(
        (
            found.refused.class_name.as_str(),
            found.refused.words.as_str()
        ),
        ("ValueError", words)
    );
    assert!(found.cause.is_unset());
    assert!(found.declined.is_empty());
    let (ended, found) = run(&[
        "--check=electromigration",
        "--listed=electromigration|_main/no/listing",
    ]);
    assert_eq!(ended.status, 1);
    assert_eq!(found.refused.class_name, "ValueError");
    assert_eq!(
        (found.cause.class_name.as_str(), found.cause.words.as_str()),
        (
            "FileNotFoundError",
            "_main/no/listing is not in the runfiles"
        )
    );
}

/// `--` and anything after it are refused by the parser before any `--in`
/// file is read.
#[test]
fn an_in_after_the_options_is_refused() {
    let argv: Vec<OsString> = ["arguments", "--out=x", "--", "--in=/no/such/file"]
        .iter()
        .map(OsString::from)
        .collect();
    let ended = crate::run(&argv);
    assert_eq!(
        ended.status,
        2,
        "{}",
        String::from_utf8_lossy(&ended.stderr)
    );
    assert!(
        String::from_utf8_lossy(&ended.stderr).contains("unexpected argument \"--\""),
        "{}",
        String::from_utf8_lossy(&ended.stderr)
    );
}

/// A write of `--out` that fails part of the way leaves the file as it
/// was: of a child whose files may hold 1,000 bytes, which a reason of
/// 200,000 passes.
#[test]
fn a_failed_write_leaves_the_file_as_it_was() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let out = root.join("limited.binpb");
    std::fs::write(&out, b"before").unwrap();
    let reasons = reasons_file("limited_reasons.binpb", &[("e", &"x".repeat(200_000))], &[]);
    let argv: Vec<OsString> = [
        "arguments".to_string(),
        format!("--out={}", out.display()),
        format!("--estimates=gf|{}", reasons.display()),
    ]
    .iter()
    .map(OsString::from)
    .collect();
    // SAFETY: the tests run on one thread; the child sets its own limit
    // and ignores the signal of a file past it, so that the write fails
    // with EFBIG, and ends without unwinding.
    let status = unsafe {
        let child = libc::fork();
        if child == 0 {
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
            let limit = libc::rlimit {
                rlim_cur: 1000,
                rlim_max: 1000,
            };
            libc::setrlimit(libc::RLIMIT_FSIZE, &limit);
            libc::_exit(crate::run(&argv).status);
        }
        let mut status = 0;
        libc::waitpid(child, &mut status, 0);
        libc::WEXITSTATUS(status)
    };
    assert_eq!(status, 1);
    let left = std::fs::read(&out).unwrap();
    assert!(left == b"before", "{} bytes", left.len());
    // And no part of it beside it.
    let parts: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".limited.binpb.")
        })
        .collect();
    assert!(parts.is_empty(), "{parts:?}");
}

/// An `--in` given twice, or beside an option's value, refused in its own
/// words, as the helper gives neither.
#[test]
fn an_in_is_alone() {
    for given in [
        &["--out=x", "--in=a", "--in=b"][..],
        &["--out=x", "--in=a", "--estimates=gf|w"][..],
        &["--out=x", "--listed-child=t|c|r", "--in=a"][..],
    ] {
        let mut argv = vec![OsString::from("arguments")];
        argv.extend(given.iter().map(OsString::from));
        let ended = crate::run(&argv);
        let said = String::from_utf8_lossy(&ended.stderr).into_owned();
        assert_eq!(ended.status, 2, "{given:?}: {said}");
        assert!(
            said.starts_with("reading arguments: error: --in "),
            "{said}"
        );
    }
}

/// An `--out` of a long name, which the file beside it, of a short name,
/// doesn't make longer than a name may be.
#[test]
fn an_out_of_a_long_name() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let out = root.join("o".repeat(250));
    let reasons = reasons_file("long_name_reasons.binpb", &[("e", "w")], &[]);
    let argv: Vec<OsString> = [
        "arguments".to_string(),
        format!("--out={}", out.display()),
        format!("--estimates=gf|{}", reasons.display()),
    ]
    .iter()
    .map(OsString::from)
    .collect();
    let ended = crate::run(&argv);
    assert_eq!(
        ended.status,
        0,
        "{}",
        String::from_utf8_lossy(&ended.stderr)
    );
    assert!(out.exists());
}

/// A `GivenArguments` wire payload whose `string` field contains non-UTF-8
/// bytes (raw invalid UTF-8 or a surrogatepass-encoded lone surrogate) is
/// refused as protobuf's `DecodeError`.
#[test]
fn non_utf8_in_given_arguments_is_refused() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    for (name, raw_value) in [
        ("invalid_byte", &b"bad\xff"[..]),
        ("lone_surrogate", &b"e|\xed\xa0\x80"[..]),
    ] {
        // GivenArguments { arguments: [GivenArgument { option: "--check", value: raw_value }] }
        // Field 1 (option) = tag 0x0a, len 7, "--check"
        // Field 2 (value)  = tag 0x12, len raw_value.len(), raw_value
        let mut arg = Vec::new();
        arg.extend_from_slice(b"\x0a\x07--check");
        arg.push(0x12);
        arg.push(u8::try_from(raw_value.len()).unwrap());
        arg.extend_from_slice(raw_value);
        // Outer field 1 (arguments) = tag 0x0a, len arg.len(), arg
        let mut wire = vec![0x0a, u8::try_from(arg.len()).unwrap()];
        wire.extend_from_slice(&arg);
        let path = root.join(format!("non_utf8_{name}.binpb"));
        std::fs::write(&path, &wire).unwrap();
        let args = tests_program::command::parse(
            crate::PROG,
            ARGUMENTS,
            &[
                COMMAND.to_string(),
                "--out=x".into(),
                format!("--in={}", path.display()),
            ],
        )
        .unwrap();
        assert_eq!(
            read(&args).unwrap_err(),
            Refused::of(Raised::new(
                "google.protobuf.message.DecodeError",
                "Error parsing message with type 'ledare.GivenArguments'"
            )),
            "{name}"
        );
    }
}
