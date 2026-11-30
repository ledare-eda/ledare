// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `stick_failures`: stick_layout's failures and what its
// steps read, each in stick_layout.py's and diagram.py's words, which
// draw_test.py holds to the Python's own on whole command lines through the
// drawing program.

use super::*;
use std::ffi::OsString;

/// A new directory of the test's own, `name`, in its temporary directory.
fn directory(name: &str) -> PathBuf {
    let base = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let found = base.join(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).expect("a directory");
    found
}

fn os(given: impl AsRef<OsStr>) -> OsString {
    given.as_ref().to_os_string()
}

/// The command line of `step` and every flag that every step requires,
/// then `more`, read.
fn arguments(step: &str, more: &[String]) -> Arguments {
    let mut argv = vec![OsString::from(step)];
    for flag in stick_arguments::REQUIRED {
        argv.push(format!("{flag}={}", &flag[2..]).into());
    }
    argv.extend(more.iter().map(OsString::from));
    stick_arguments::parse(&argv, &[]).expect("parsed")
}

#[test]
fn a_directory_given_as_the_diagram_is_read_as_its_one_derived_source() {
    let at = directory("derived");
    std::fs::write(at.join("layout"), b"").expect("written");
    assert_eq!(diagram_of(at.as_os_str()), Ok(at.join("layout")));
    std::fs::write(at.join("other"), b"").expect("written");
    assert_eq!(
        diagram_of(at.as_os_str()).map_err(|failure| failure.said()),
        Err(format!(
            "{0}: ValueError: {0}: the block's own layout's derived source is its one file, not \
             2",
            at.display()
        ))
    );
    let file = at.join("block.stk");
    assert_eq!(diagram_of(file.as_os_str()), Ok(file.clone()));
    // Paths are kept as given without `pathlib` normalization (trailing `/` stays).
    let slashed = os(format!("{}/", file.display()));
    assert_eq!(diagram_of(&slashed), Ok(PathBuf::from(&slashed)));
}

#[test]
fn the_banner_names_the_block_its_pdk_what_it_cant_be_drawn_from_and_the_step() {
    let at = directory("banner");
    let lead = |what: &str, step: &str| {
        format!(
            "The layout of block on pdk can't be drawn from {what} (step {step}): nothing that \
             reads the layout can be built until it can.\nwhy"
        )
    };
    let diagram = at.join("block.stk");
    let given = format!("--diagram={}", diagram.display());
    assert_eq!(
        banner(
            &arguments("declarations", std::slice::from_ref(&given)),
            "why"
        ),
        lead("its stick diagram, block.stk", "declarations")
    );
    // The block's own layout, its derived source a directory's one file.
    let source = at.join("source");
    std::fs::create_dir_all(&source).expect("a directory");
    std::fs::write(source.join("layout"), b"").expect("written");
    assert_eq!(
        banner(
            &arguments("expand", &[format!("--diagram={}", source.display())]),
            "why"
        ),
        lead(
            "its stick diagram's own layout, apart from its subcells",
            "expand"
        )
    );
    // A subcell's, by its part's name, read again.
    let part = at.join("part.binpb");
    std::fs::write(
        &part,
        Part {
            name: "held".to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .expect("written");
    assert_eq!(
        banner(
            &arguments(
                "expand",
                &[given.clone(), format!("--part={}", part.display())]
            ),
            "why"
        ),
        lead("its stick diagram's subcell held", "expand")
    );
    // A procedural layout's script, by its file.
    assert_eq!(
        banner(
            &arguments("draw", &["--script=drawn.stk.star".to_string()]),
            "why"
        ),
        lead("its procedural layout, drawn.stk.star", "draw")
    );
}

#[test]
fn an_unread_file_is_its_oserrors_class_and_words() {
    let at = directory("unread");
    let missing = at.join("missing.binpb");
    match read_bytes(missing.as_os_str()) {
        Err(Failure::Raised(raised)) => {
            assert_eq!(raised.class, "FileNotFoundError");
            assert_eq!(
                raised.words,
                format!(
                    "[Errno 2] No such file or directory: '{}'",
                    missing.display()
                )
            );
            assert_eq!(raised.errno, Some(2));
        }
        other => panic!("{other:?}"),
    }
    match read_bytes(at.as_os_str()) {
        Err(Failure::Raised(raised)) => assert_eq!(raised.class, "IsADirectoryError"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_message_that_doesnt_decode_is_refused_in_protobufs_words() {
    let at = directory("undecoded");
    let file = at.join("part.binpb");
    std::fs::write(&file, b"\xff\xff").expect("written");
    assert_eq!(
        decoded::<Part>(file.as_os_str()).map_err(|failure| failure.said()),
        Err(format!(
            "{}: DecodeError: Error parsing message with type 'ledare.stick.Part'",
            file.display()
        ))
    );
}

#[test]
fn the_parameters_message_is_read_from_its_texts_header() {
    let at = directory("header");
    let text = at.join("parameters.txtpb");
    std::fs::write(&text, "# proto-message: a.B\nx: 1\n").expect("written");
    assert_eq!(header(text.as_os_str(), "p.txtpb"), Ok("a.B".to_string()));
    std::fs::write(&text, "x: 1\n").expect("written");
    assert_eq!(
        header(text.as_os_str(), "p.txtpb"),
        Err(Failure::Refused(
            "p.txtpb has no `# proto-message:` header".to_string()
        ))
    );
    std::fs::write(&text, b"\xff").expect("written");
    assert_eq!(
        header(text.as_os_str(), "p.txtpb"),
        Err(Failure::Refused(
            "p.txtpb: invalid utf-8 sequence of 1 bytes from index 0".to_string()
        ))
    );
}

#[test]
fn a_diagram_under_a_directory_that_cant_be_searched_is_its_permission_error() {
    // pathlib's `is_dir` ignores a missing file, a loop and a file in a
    // path's middle, and raises the rest, which ended the Python's step in
    // a traceback (Sol's review of !1455).
    use std::os::unix::fs::PermissionsExt;
    let at = directory("denied");
    let denied = at.join("denied");
    std::fs::create_dir_all(&denied).expect("a directory");
    std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o600)).expect("made");
    let file = denied.join("file");
    let found = diagram_of(file.as_os_str()).map_err(|failure| failure.said());
    std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o700)).expect("made");
    assert_eq!(
        found,
        Err(format!(
            "{0}: PermissionError: [Errno 13] Permission denied: '{0}'",
            file.display()
        ))
    );
    // A loop, as a missing file, is no directory: the path itself.
    let looped = at.join("loop");
    std::os::unix::fs::symlink("loop", &looped).expect("linked");
    assert_eq!(diagram_of(looped.as_os_str()), Ok(looped.clone()));
}

#[test]
fn the_current_directorys_derived_source_keeps_the_given_prefix() {
    let at = directory("current");
    std::fs::write(at.join("layout"), b"").expect("written");
    let before = std::env::current_dir().expect("a directory");
    std::env::set_current_dir(&at).expect("entered");
    let found = diagram_of(OsStr::new("."));
    std::env::set_current_dir(before).expect("left");
    assert_eq!(found, Ok(PathBuf::from("./layout")));
}

// macOS filesystems reject the non-UTF-8 filenames this test creates.
#[cfg(not(target_os = "macos"))]
#[test]
fn non_utf8_paths_open_directly_and_format_with_lossy_fffd() {
    let at = directory("non_utf8");
    let present = at.join(OsStr::from_bytes(b"ok_\xff.binpb"));
    std::fs::write(&present, b"hello").expect("written");
    assert_eq!(read_bytes(present.as_os_str()), Ok(b"hello".to_vec()));
    let source = Source::Diagram(present);
    assert_eq!(source.raw_name(), OsStr::from_bytes(b"ok_\xff.binpb"));
    assert!(source.raw_name().to_str().is_none());
    assert_eq!(source.name(), "ok_\u{fffd}.binpb");
    let under_non_utf8 = Source::Diagram(at.join(OsStr::from_bytes(b"dir_\xff")).join("block.stk"));
    assert_eq!(under_non_utf8.raw_name().to_str(), Some("block.stk"));

    let missing = at.join(OsStr::from_bytes(b"missing_\xff.binpb"));
    let err = read_bytes(missing.as_os_str()).expect_err("missing");
    let said = err.said();
    assert!(said.contains("missing_\u{fffd}.binpb"), "{said}");
    assert!(!said.contains("\\udc"), "{said}");
}

#[test]
fn the_banner_reads_a_part_as_the_step_read_it() {
    // A part of more unknown fields than buffa's default bound, which the
    // step read: its name in the banner too (Sol's review of !1455).
    let at = directory("unknown_fields");
    let mut bytes = Part {
        name: "held".to_string(),
        ..Default::default()
    }
    .encode_to_vec();
    for _ in 0..1_000_001 {
        bytes.extend_from_slice(b"\xa0\x06\x01");
    }
    let part = at.join("part.binpb");
    std::fs::write(&part, &bytes).expect("written");
    assert!(decoded::<Part>(part.as_os_str()).is_ok());
    assert!(
        banner(
            &arguments("expand", &[format!("--part={}", part.display())]),
            "why"
        )
        .contains("its stick diagram's subcell held (step expand)")
    );
}
