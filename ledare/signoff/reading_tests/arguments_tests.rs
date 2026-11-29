//! What a block's arguments say, as listing.py reads them: each kind in
//! the order of its arguments, listing's refusals, and the mode's file.

use std::ffi::OsString;

use buffa::DecodeOptions;
use exceptions_rust_proto::ledare::CheckExceptions;

use super::*;

/// The str of a field's code points, which the tests' are, UTF-8.
fn t(code_points: &[u8]) -> &str {
    std::str::from_utf8(code_points).unwrap()
}

fn parsed(argv: &[&str]) -> Result<ListingArguments, Refused> {
    let mut all: Vec<String> = vec![COMMAND.to_string(), "--out=x".to_string()];
    all.extend(argv.iter().map(|a| a.to_string()));
    read(&tests_program::command::parse(crate::PROG, ARGUMENTS, &all).unwrap())
}

/// The declines, the overrides and the figures, each in its arguments'
/// order, and listing.py's refusal of one that isn't one.
#[test]
fn the_estimates_and_figures_are_listing_s() {
    let found = parsed(&[
        "--declined-estimate=b|why b",
        "--declined-estimate=a|why a",
        "--estimate-override=gf|e|ours",
        "--estimate-override=sky|e|theirs",
        "--transient-figure=gf|io|1.5|0.25|the pads|ring",
        "--transient-figure=gf|core|1.1|0.05|w",
    ])
    .unwrap();
    let declined: Vec<(&str, &str)> = found
        .declined
        .iter()
        .map(|d| (t(&d.estimate), t(&d.why)))
        .collect();
    assert_eq!(declined, [("b", "why b"), ("a", "why a")]);
    let overridden: Vec<(&str, &str, &str)> = found
        .overridden
        .iter()
        .map(|o| (t(&o.pdk), t(&o.estimate), t(&o.why)))
        .collect();
    assert_eq!(overridden, [("gf", "e", "ours"), ("sky", "e", "theirs")]);
    let figures: Vec<(&str, f64, &str)> = found
        .transient_figures
        .iter()
        .map(|f| (t(&f.device_class), f.peak, t(&f.why)))
        .collect();
    assert_eq!(figures, [("io", 1.5, "the pads|ring"), ("core", 1.1, "w")]);
    assert_eq!(
        parsed(&["--transient-figure=gf|io|x|1|w"])
            .unwrap_err()
            .class,
        "ValueError"
    );
    assert_eq!(
        parsed(&["--declined-estimate=nobar"]).unwrap_err().class,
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
        .map(|o| (t(&o.check), t(&o.why)))
        .collect();
    assert_eq!(own, [("electromigration", "no layout")]);
    let children: Vec<(&str, &str, &str)> = found
        .child_opted_out
        .iter()
        .map(|o| (t(&o.target), t(&o.check), t(&o.why)))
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
            words: b"cannot read CheckExceptions for electromigration from _main/no/listing: \
                     _main/no/listing is not in the runfiles"
                .to_vec(),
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
        t(&refused.words).starts_with("corrupt CheckExceptions for electromigration in "),
        "{refused:?}"
    );
    let cause = refused.cause.expect("its cause");
    assert_eq!(cause.class, "google.protobuf.message.DecodeError");
    assert!(t(&refused.words).ends_with(&format!(": {}", t(&cause.words))));
}

/// The mode writes what it reads to `--out`, printing nothing.
#[test]
fn the_mode_writes_its_file() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let out = root.join("arguments.binpb");
    let argv: Vec<OsString> = [
        "arguments".to_string(),
        format!("--out={}", out.display()),
        "--declined-estimate=e|why".into(),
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
    assert_eq!(found.declined[0].estimate, b"e");
}

/// The arguments of a file, `--in`: of any length, of a NUL, and of a lone surrogate, which listing.py
/// read as any other code point; and what reading the file raised.
#[test]
fn the_arguments_of_a_file() {
    use listing_arguments_rust_proto::ledare::GivenArgument;
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let file = root.join("given.binpb");
    let long = "x".repeat(200_000);
    let given = |option: &str, value: &[u8]| GivenArgument {
        option: option.into(),
        value: value.to_vec(),
        ..Default::default()
    };
    let written = GivenArguments {
        arguments: vec![
            given("--declined-estimate", format!("e|{long}").as_bytes()),
            given("--declined-estimate", b"f|a\0b\nc"),
            // "\ud800", as UTF-8 with surrogates passed.
            given("--declined-estimate", b"h|\xed\xa0\x80"),
        ],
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
    let whys: Vec<&[u8]> = found.declined.iter().map(|d| d.why.as_slice()).collect();
    assert_eq!(whys, [long.as_bytes(), b"a\0b\nc", b"\xed\xa0\x80"]);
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
        t(&cause.words),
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
    let (ended, found) = run(&["--declined-estimate=a\r\nb"]);
    let words = "--declined-estimate=a\r\nb isn't <estimate>|<why>";
    assert_eq!(ended.status, 1);
    assert_eq!(
        String::from_utf8(ended.stderr).unwrap(),
        format!("ValueError: {words}\n")
    );
    assert_eq!(
        (found.refused.class_name.as_str(), t(&found.refused.words)),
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
        (found.cause.class_name.as_str(), t(&found.cause.words)),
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
    let argv: Vec<OsString> = [
        "arguments".to_string(),
        format!("--out={}", out.display()),
        format!("--declined-estimate=e|{}", "x".repeat(200_000)),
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
        &["--out=x", "--in=a", "--declined-estimate=e|w"][..],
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
    let argv: Vec<OsString> = [
        "arguments".to_string(),
        format!("--out={}", out.display()),
        "--declined-estimate=e|w".into(),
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

/// A str's code points as the OS's bytes, as `os.fsencode` makes them, and
/// back, as `os.fsdecode` decodes them: a byte that isn't UTF-8 the
/// surrogate that escapes it; another surrogate refused, by its position.
#[test]
fn paths_as_the_os_bytes() {
    // "a\udcffé", as UTF-8 with surrogates passed.
    let given = b"a\xed\xb3\xbf\xc3\xa9";
    assert_eq!(fs_bytes(given), Ok(b"a\xff\xc3\xa9".to_vec()));
    assert_eq!(fs_code_points(b"a\xff\xc3\xa9"), given.to_vec());
    // "ab\ud800".
    assert_eq!(fs_bytes(b"ab\xed\xa0\x80"), Err((2, 0xD800)));
    // An absolute path of it, which no file is at, as `Path.exists` finds
    // none of a path that doesn't encode.
    let refused = read_listing(b"/ab\xed\xa0\x80").unwrap_err();
    assert_eq!(refused.cause.class.as_str(), "FileNotFoundError");
    assert_eq!(
        refused.cause.words,
        b"/ab\xed\xa0\x80 is not in the runfiles"
    );
    assert_eq!(refused.words, Some(refused.cause.words.clone()));
    // One that isn't normalized, refused in its str's words.
    let refused = read_listing(b"_main/../ab\xed\xa0\x80").unwrap_err();
    assert_eq!(
        (refused.cause.class.as_str(), refused.cause.words.as_slice()),
        (
            "ValueError",
            b"path is not normalized: \"_main/../ab\xed\xa0\x80\"".as_slice()
        )
    );
    assert_eq!(refused.words, None);
}

/// A `GivenArguments` IPC request carrying a non-UTF-8 `--check` name is
/// refused as `ValueError` rather than accepted with U+FFFD replacement.
#[test]
fn non_utf8_check_in_given_arguments_is_refused() {
    use listing_arguments_rust_proto::ledare::{GivenArgument, GivenArguments};
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let path = root.join("non_utf8_check.binpb");
    let request = GivenArguments {
        arguments: vec![GivenArgument {
            option: "--check".to_string(),
            value: b"bad\xff".to_vec(),
            ..Default::default()
        }],
        ..Default::default()
    };
    std::fs::write(&path, request.encode_to_vec()).unwrap();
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
            "ValueError",
            "--check value is not UTF-8: \"bad\u{fffd}\""
        ))
    );
}
