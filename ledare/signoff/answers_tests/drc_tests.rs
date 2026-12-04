// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The DRC test's files as answers_reading.py read them: the PDK's
//! descriptor and sign-off file by its name, merged as `signoff.whole`
//! merges them, the block's declines of the package guidelines, and
//! KLayout's files copied as `shutil.copytree` copies them, each refusal
//! in its Python class and words.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use manifest_rust_proto::ledare::PdkManifest;
use manifest_rust_proto::ledare::pdk_manifest::PathKind;

use super::*;

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    if made.exists() {
        let _ = std::process::Command::new("chmod")
            .args(["-R", "u+w"])
            .arg(&made)
            .status();
    }
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// `run` with the runfiles of `manifest` alone, as a test's are.
fn with_manifest<T>(manifest: &Path, run: impl FnOnce() -> T) -> T {
    let kept: Vec<(&str, Option<OsString>)> = ["RUNFILES_MANIFEST_FILE", "RUNFILES_DIR"]
        .into_iter()
        .map(|name| (name, std::env::var_os(name)))
        .collect();
    // SAFETY: the tests run on one thread, which alone reads the
    // environment.
    unsafe {
        std::env::set_var("RUNFILES_MANIFEST_FILE", manifest);
        std::env::remove_var("RUNFILES_DIR");
    }
    let found = run();
    for (name, value) in kept {
        // SAFETY: as above.
        unsafe {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
    found
}

/// The PDK's catalogue of its descriptor's answers and its sign-off
/// file's, merged; each file missing in pdk.py's and signoff.py's words; a
/// sign-off file that answers a descriptor's hazard refused as `whole`
/// refuses it.
#[test]
fn the_catalogue_is_signoff_py_s() {
    use pdk_rust_proto::ledare::TapDistance;
    use signoff_rust_proto::ledare::{MatchedCutGuideline, PackageGuidelines};
    let at = directory("catalogue");
    let descriptor = Pdk {
        name: "toy".into(),
        ..Default::default()
    };
    let mut answers_file = Signoff::default();
    *answers_file.package_guidelines.get_or_insert_default() = PackageGuidelines {
        matched_cuts: vec![MatchedCutGuideline {
            guideline: "V1.a".into(),
            ..Default::default()
        }],
        redundant_cuts: vec!["V2.b".into()],
        ..Default::default()
    };
    let manifest = at.join("MANIFEST");
    let pdk_manifest = at.join("toy_manifest.binpb");
    let pdk_manifest_proto = PdkManifest {
        name: "toy".into(),
        path_kind: PathKind::RLOCATION_PATH.into(),
        descriptor: "_main/pdks/toy/toy.binpb".into(),
        signoff: "_main/pdks/toy/toy_signoff.binpb".into(),
        ..Default::default()
    };
    std::fs::write(&pdk_manifest, pdk_manifest_proto.encode_to_vec()).unwrap();
    let write = |descriptor: &Pdk, answers_file: &Signoff| {
        std::fs::write(at.join("toy.binpb"), descriptor.encode_to_vec()).unwrap();
        std::fs::write(at.join("toy_signoff.binpb"), answers_file.encode_to_vec()).unwrap();
    };
    write(&descriptor, &answers_file);
    std::fs::write(
        &manifest,
        format!(
            "_main/pdks/toy/toy_manifest.binpb {}\n\
             _main/pdks/toy/toy.binpb {}\n\
             _main/pdks/toy/toy_signoff.binpb {}\n",
            pdk_manifest.display(),
            at.join("toy.binpb").display(),
            at.join("toy_signoff.binpb").display()
        ),
    )
    .unwrap();
    let (_, whole) =
        with_manifest(&manifest, || answers("_main/pdks/toy/toy_manifest.binpb")).expect("read");
    let guidelines = whole.package_guidelines.as_option().unwrap();
    assert_eq!(guidelines.matched_cuts[0].guideline, "V1.a");
    assert_eq!(guidelines.redundant_cuts, ["V2.b"]);
    // Of a manifest that the runfiles don't hold, FileNotFoundError; of a
    // sign-off file that they don't, FileNotFoundError.
    let missing = with_manifest(&manifest, || {
        answers("_main/pdks/other/other_manifest.binpb")
    })
    .unwrap_err();
    assert_eq!(missing.class, "FileNotFoundError");
    std::fs::write(
        &manifest,
        format!(
            "_main/pdks/toy/toy_manifest.binpb {}\n_main/pdks/toy/toy.binpb {}\n",
            pdk_manifest.display(),
            at.join("toy.binpb").display()
        ),
    )
    .unwrap();
    let missing_signoff =
        with_manifest(&manifest, || answers("_main/pdks/toy/toy_manifest.binpb")).unwrap_err();
    assert_eq!(missing_signoff.class, "FileNotFoundError");
    // A sign-off file that answers the tap distance, the descriptor's.
    std::fs::write(
        &manifest,
        format!(
            "_main/pdks/toy/toy_manifest.binpb {}\n\
             _main/pdks/toy/toy.binpb {}\n\
             _main/pdks/toy/toy_signoff.binpb {}\n",
            pdk_manifest.display(),
            at.join("toy.binpb").display(),
            at.join("toy_signoff.binpb").display()
        ),
    )
    .unwrap();
    *answers_file.tap_distance.get_or_insert_default() = TapDistance::default();
    write(&descriptor, &answers_file);
    assert_eq!(
        with_manifest(&manifest, || answers("_main/pdks/toy/toy_manifest.binpb")).unwrap_err(),
        Raised::new(
            "ledare.pdk.pdk.PdkError",
            "toy_signoff.txtpb answers tap_distance, which programs that draw or simulate \
             read: answer it in toy.txtpb"
        )
    );
}

/// A block's declines of the package guidelines, of its extracted files:
/// the ValueError of one that can't be read, of one that doesn't decode,
/// and of one that names a guideline again, in guidelines.py's words; a
/// lookup's error of another class as it is.
#[test]
fn the_declines_are_guidelines_py_s() {
    use exceptions_rust_proto::ledare::{ExtractedGuideline, GuidelineOutput};
    let at = directory("declines");
    let declined = |guideline: &str| {
        GuidelineDeclines {
            declines: vec![ExtractedGuideline {
                guideline: guideline.into(),
                why: "declined".into(),
                outputs: vec![GuidelineOutput {
                    name: Some("a".into()),
                    count: Some(1),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec()
    };
    std::fs::write(at.join("a"), declined("G1")).unwrap();
    std::fs::write(at.join("b"), declined("G2")).unwrap();
    std::fs::write(at.join("again"), declined("G1")).unwrap();
    std::fs::write(at.join("corrupt"), b"\x0a\xff").unwrap();
    let path = |name: &str| at.join(name).to_str().unwrap().to_string();
    let found = listed_declines(&[&path("a"), &path("b")]).expect("read");
    let names: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(names, ["G1", "G2"]);
    // A decline of two outputs, each counted, with its reason, whole, as
    // guidelines_test.py's file held it.
    let output = |name: &str, count: i32| GuidelineOutput {
        name: Some(name.into()),
        count: Some(count),
        ..Default::default()
    };
    std::fs::write(
        at.join("two"),
        GuidelineDeclines {
            declines: vec![ExtractedGuideline {
                guideline: "DFM.2".into(),
                why: "measured route capacitance".into(),
                outputs: vec![output("DFM.2_Metal3", 2), output("DFM.2_Metal4", 1)],
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    assert_eq!(
        listed_declines(&[&path("two")]).expect("read"),
        [(
            "DFM.2".to_string(),
            vec![
                ("DFM.2_Metal3".to_string(), 2),
                ("DFM.2_Metal4".to_string(), 1)
            ],
            "measured route capacitance".to_string()
        )]
    );
    let raised = listed_declines(&["_main/no/declines"]).unwrap_err();
    assert_eq!(
        raised,
        Raised::new(
            "ValueError",
            "cannot read GuidelineDeclines from _main/no/declines: _main/no/declines is not in \
             the runfiles"
        )
    );
    assert_eq!(
        listed_declines(&[&path("corrupt")]).unwrap_err(),
        Raised::new(
            "ValueError",
            format!(
                "corrupt GuidelineDeclines in {}: Error parsing message with type \
                 'ledare.GuidelineDeclines'",
                path("corrupt")
            )
        )
    );
    assert_eq!(
        listed_declines(&[&path("a"), &path("again")])
            .unwrap_err()
            .class,
        "ValueError"
    );
    assert_eq!(
        listed_declines(&["_main/a/../b"]).unwrap_err(),
        Raised::new("ValueError", "path is not normalized: \"_main/a/../b\"")
    );
}

/// KLayout's files copied as `shutil.copytree(..., dirs_exist_ok=True)`
/// copies them: into a directory that may be there, each file's bytes,
/// mode and time, each directory's tree; what can't be copied an entry of
/// a shutil.Error, of every entry; a source that can't be listed its
/// OSError.
#[test]
fn a_tree_is_copied_as_copytree_copies_it() {
    let at = directory("trees");
    let src = at.join("src");
    std::fs::create_dir_all(src.join("inner")).unwrap();
    std::fs::write(src.join("drc.lyrdb"), b"<report-database/>").unwrap();
    std::fs::write(src.join("inner/x"), b"x").unwrap();
    std::fs::set_permissions(
        src.join("drc.lyrdb"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    std::fs::File::open(src.join("inner/x"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    let dst = at.join("dst");
    std::fs::create_dir_all(&dst).unwrap();
    copytree(&src, &dst).expect("copied");
    assert_eq!(
        std::fs::read(dst.join("drc.lyrdb")).unwrap(),
        b"<report-database/>"
    );
    assert_eq!(
        std::fs::metadata(dst.join("drc.lyrdb"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o444
    );
    assert_eq!(
        std::fs::metadata(dst.join("inner/x"))
            .unwrap()
            .modified()
            .unwrap(),
        old
    );
    // Again over the copy, whose read-only file can't be written: an entry
    // of a shutil.Error, the others copied.
    let raised = copytree(&src, &dst).unwrap_err();
    assert_eq!(raised.class, "shutil.Error");
    let src_lyrdb = src.join("drc.lyrdb").display().to_string();
    let dst_lyrdb = dst.join("drc.lyrdb").display().to_string();
    let denied = format!("{dst_lyrdb}: Permission denied (os error 13)");
    assert_eq!(
        raised.words,
        format!("[({src_lyrdb:?}, {dst_lyrdb:?}, {denied:?})]")
    );
    assert_eq!(
        copytree(&at.join("missing"), &at.join("elsewhere")).unwrap_err(),
        Raised::new(
            "FileNotFoundError",
            format!(
                "{}: No such file or directory (os error 2)",
                at.join("missing").display()
            )
        )
    );
}

/// `bytes` of field `number`, of a length.
fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
    let mut found = vec![number << 3 | 2, u8::try_from(bytes.len()).unwrap()];
    found.extend_from_slice(bytes);
    found
}

/// A deck's answer of KLayout's deck and the rule `rule`, a `DeckRules`.
fn deck_of(rule: &str) -> Vec<u8> {
    [vec![0x08, 2], field(2, rule.as_bytes())].concat()
}

/// The catalogue of the descriptor's own answers, each of its known fields
/// alone, as `whole` copies its known fields and upb reads them: a field
/// that `DescriptorSignoff` doesn't know, whose number is `Signoff`'s
/// antenna's, no answer; a varint under a message's number, in the
/// descriptor and in the sign-off file, unknown; and the sign-off file
/// found by the name that the descriptor gives, as signoff.py's `_file`
/// finds it by `pdk.name`.
#[test]
fn the_descriptor_s_own_answers_are_its_known_fields() {
    let at = directory("descriptor");
    let pdk_manifest = at.join("toy_manifest.binpb");
    std::fs::write(
        &pdk_manifest,
        PdkManifest {
            name: "toy".into(),
            path_kind: PathKind::RLOCATION_PATH.into(),
            descriptor: "_main/pdks/toy/toy.binpb".into(),
            signoff: "_main/pdks/toy/toy_signoff.binpb".into(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let manifest = at.join("MANIFEST");
    std::fs::write(
        &manifest,
        format!(
            "_main/pdks/toy/toy_manifest.binpb {}\n\
             _main/pdks/toy/toy.binpb {}\n\
             _main/pdks/toy/toy_signoff.binpb {}\n",
            pdk_manifest.display(),
            at.join("toy.binpb").display(),
            at.join("toy_signoff.binpb").display()
        ),
    )
    .unwrap();
    let read = |descriptor: &[u8], file: &[u8]| {
        std::fs::write(at.join("toy.binpb"), descriptor).unwrap();
        std::fs::write(at.join("toy_signoff.binpb"), file).unwrap();
        with_manifest(&manifest, || answers("_main/pdks/toy/toy_manifest.binpb"))
    };
    let named = field(1, b"toy");
    // The tap distance's deck, the descriptor's own answer, and an antenna
    // answer of a number that `DescriptorSignoff` doesn't know.
    let tap = field(2, &field(2, &deck_of("X.0")));
    let antenna = field(1, &field(2, &deck_of("X.1")));
    let descriptor = [
        named.clone(),
        field(13, &[tap, antenna].concat()),
        vec![0x08, 1],
    ]
    .concat();
    let (bytes, whole) = read(&descriptor, b"\x10\x01").expect("read");
    let tap_distance = whole
        .tap_distance
        .as_option()
        .expect("the descriptor's answer");
    assert!(
        format!("{tap_distance:?}").contains("X.0"),
        "{tap_distance:?}"
    );
    assert!(whole.antenna.as_option().is_none(), "{:?}", whole.antenna);
    // The catalogue's bytes, which catalogue.rs reads: the same answers, of
    // known fields alone.
    let merged: Signoff = decoded(&bytes, "Signoff").expect("the catalogue");
    assert_eq!(merged, whole);
    assert_eq!(known(&bytes, "Signoff").unwrap(), bytes);
    // Bytes that upb refuses, of each file.
    assert_eq!(
        read(b"\x0a\x01\xff", b"").unwrap_err(),
        Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.Pdk'"
        )
    );
    assert_eq!(
        read(&named, b"\x0a\x05").unwrap_err(),
        Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.Signoff'"
        )
    );
}

/// A file of declines of a varint under a message's number read as upb
/// reads it, of its known fields alone.
#[test]
fn a_decline_s_unknown_fields_are_left_out() {
    let at = directory("declines_unknown");
    use exceptions_rust_proto::ledare::{ExtractedGuideline, GuidelineOutput};
    let decline = GuidelineDeclines {
        declines: vec![ExtractedGuideline {
            guideline: "G1".into(),
            why: "declined".into(),
            outputs: vec![GuidelineOutput {
                name: Some("a".into()),
                count: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();
    std::fs::write(at.join("a"), [decline, vec![0x08, 1]].concat()).unwrap();
    let found = listed_declines(&[at.join("a").to_str().unwrap()]).expect("read");
    let names: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(names, ["G1"]);
}

/// KLayout's report read as ElementTree's `parse` reads it: of a directory,
/// the IsADirectoryError that opening it raises, not a ParseError.
#[test]
fn a_report_that_cant_be_opened_raises_what_open_raises() {
    let at = directory("lyrdb");
    let lyrdb = at.join("drc.lyrdb");
    std::fs::create_dir_all(&lyrdb).unwrap();
    assert_eq!(
        checked_rules(&lyrdb).unwrap_err(),
        Raised::new(
            "IsADirectoryError",
            format!("{}: Is a directory (os error 21)", lyrdb.display())
        )
    );
    std::fs::remove_dir(&lyrdb).unwrap();
    std::fs::write(&lyrdb, b"<").unwrap();
    assert_eq!(
        checked_rules(&lyrdb).unwrap_err().class,
        "xml.etree.ElementTree.ParseError"
    );
}

/// What `shutil.copytree` copies of a file as CPython 3.12.12's copies it
/// (`copy2`, `copyfile`, `copystat`): into a directory of its name where
/// the copy's path is one; its extended attributes; its access time as its
/// stat gave it before the copy read it; a write's failure in its errno's
/// words, on Linux; a named pipe's SpecialFileError,
/// source or copy; and a copy that is the source's file a SameFileError,
/// which `errors.extend` takes a character at a time. Its extended
/// attributes on Linux alone, where CPython copies them.
#[test]
fn a_file_is_copied_as_copy2_copies_it() {
    use std::os::unix::fs::MetadataExt;
    let at = directory("copy2");
    let src = at.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("report.rdb"), b"source").unwrap();
    let set =
        std::ffi::CString::new(src.join("report.rdb").as_os_str().as_encoded_bytes()).unwrap();
    // Extended attributes, which CPython copies on Linux alone.
    #[cfg(target_os = "linux")]
    let (name, value) = (c"user.fixture", b"attribute");
    // SAFETY: a NUL-ended path and name, and the value's bytes.
    #[cfg(target_os = "linux")]
    let attributed = unsafe {
        libc::setxattr(
            set.as_ptr(),
            name.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
        )
    } == 0;
    let atime = |path: &Path| {
        let found = std::fs::metadata(path).unwrap();
        found.atime() * 1_000_000_000 + found.atime_nsec()
    };
    let times = [
        libc::timespec {
            tv_sec: 1,
            tv_nsec: 0,
        },
        libc::timespec {
            tv_sec: 2,
            tv_nsec: 0,
        },
    ];
    // SAFETY: a NUL-ended path and two timespecs.
    assert_eq!(
        unsafe { libc::utimensat(libc::AT_FDCWD, set.as_ptr(), times.as_ptr(), 0) },
        0
    );
    // A link to a directory, whose tree is copied as a directory's.
    std::fs::create_dir_all(at.join("elsewhere")).unwrap();
    std::fs::write(at.join("elsewhere/inner"), b"inner").unwrap();
    std::os::unix::fs::symlink(at.join("elsewhere"), src.join("linked")).unwrap();
    // A directory where the copy goes: copied into it.
    let dst = at.join("dst");
    std::fs::create_dir_all(dst.join("report.rdb")).unwrap();
    copytree(&src, &dst).expect("copied");
    let copied = dst.join("report.rdb/report.rdb");
    assert_eq!(atime(&copied), 1_000_000_000);
    assert_eq!(std::fs::read(&copied).unwrap(), b"source");
    assert_eq!(std::fs::read(dst.join("linked/inner")).unwrap(), b"inner");
    std::fs::remove_file(src.join("linked")).unwrap();
    #[cfg(target_os = "linux")]
    if attributed {
        let path = std::ffi::CString::new(copied.as_os_str().as_encoded_bytes()).unwrap();
        let mut found = [0u8; 16];
        // SAFETY: `found` holds its length of bytes.
        let size = unsafe {
            libc::getxattr(
                path.as_ptr(),
                name.as_ptr(),
                found.as_mut_ptr().cast(),
                found.len(),
            )
        };
        assert_eq!(usize::try_from(size).ok(), Some(value.len()));
        assert_eq!(&found[..value.len()], value);
    }
    // A copy that is the source's file, by a hard link.
    let linked = at.join("linked");
    std::fs::create_dir_all(&linked).unwrap();
    std::fs::hard_link(src.join("report.rdb"), linked.join("report.rdb")).unwrap();
    let raised = copytree(&src, &linked).unwrap_err();
    let words = format!(
        "{} and {} are the same file",
        src.join("report.rdb").display(),
        linked.join("report.rdb").display()
    );
    assert_eq!(raised, Raised::new("shutil.Error", format!("[{words:?}]")));
    // A copy whose writes fail, to Linux's full device: Rust's `io::Error`
    // wording, as `_fastcopy_sendfile` gives up for `copyfileobj`.
    #[cfg(target_os = "linux")]
    {
        let full = at.join("full");
        std::fs::create_dir_all(&full).unwrap();
        std::os::unix::fs::symlink("/dev/full", full.join("report.rdb")).unwrap();
        let src_file = src.join("report.rdb").display().to_string();
        let full_file = full.join("report.rdb").display().to_string();
        assert_eq!(
            copytree(&src, &full).unwrap_err().words,
            format!("[({src_file:?}, {full_file:?}, \"No space left on device (os error 28)\")]")
        );
    }
    // Named pipes, of the source and of the copy.
    let piped = at.join("piped");
    std::fs::create_dir_all(&piped).unwrap();
    let fifo = |path: &Path| {
        let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
        // SAFETY: a NUL-ended path.
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    };
    fifo(&piped.join("pipe"));
    let out = at.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let pipe = piped.join("pipe").display().to_string();
    let into = out.join("pipe").display().to_string();
    let pipe_err = format!("`{pipe}` is a named pipe");
    assert_eq!(
        copytree(&piped, &out).unwrap_err(),
        Raised::new(
            "shutil.Error",
            format!("[({pipe:?}, {into:?}, {pipe_err:?})]")
        )
    );
    std::fs::remove_file(piped.join("pipe")).unwrap();
    std::fs::write(piped.join("pipe"), b"p").unwrap();
    std::fs::remove_file(out.join("pipe")).ok();
    fifo(&out.join("pipe"));
    let into_err = format!("`{into}` is a named pipe");
    assert_eq!(
        copytree(&piped, &out).unwrap_err().words,
        format!("[({pipe:?}, {into:?}, {into_err:?})]")
    );
}

/// A manifest that isn't there surfaces `@rules_rust//rust/runfiles`'s I/O
/// error rather than reporting the PDK missing from runfiles.
#[test]
fn a_missing_manifest_is_its_own_error() {
    let at = directory("no_manifest");
    let gone = at.join("MANIFEST");
    let raised = with_manifest(&gone, || answers("toy")).unwrap_err();
    assert_eq!(
        raised,
        Raised::new(
            "FileNotFoundError",
            "runfiles: No such file or directory (os error 2)"
        )
    );
}

/// A tree's directory that can't be listed an entry of the shutil.Error,
/// the rest copied.
#[test]
fn an_unlisted_directory_is_an_error_s_entry() {
    let at = directory("unlisted");
    let src = at.join("src");
    std::fs::create_dir_all(src.join("locked")).unwrap();
    std::fs::write(src.join("kept"), b"k").unwrap();
    std::fs::set_permissions(src.join("locked"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let listed = std::fs::read_dir(src.join("locked")).is_ok();
    let dst = at.join("dst");
    let copied = copytree(&src, &dst);
    std::fs::set_permissions(src.join("locked"), std::fs::Permissions::from_mode(0o700)).unwrap();
    if listed {
        return;
    }
    let raised = copied.unwrap_err();
    assert_eq!(raised.class, "shutil.Error");
    let src_locked = src.join("locked").display().to_string();
    let dst_locked = dst.join("locked").display().to_string();
    let denied = format!("{src_locked}: Permission denied (os error 13)");
    assert!(
        raised
            .words
            .contains(&format!("({src_locked:?}, {dst_locked:?}, {denied:?})")),
        "{}",
        raised.words
    );
    assert_eq!(std::fs::read(dst.join("kept")).unwrap(), b"k");
}

/// The DRC test of a report of a failing rule and a guideline's finding:
/// each deck with its options, each rule, where each violation is, and
/// what fails it; the redundant cuts' guideline judged by their check, not
/// by DRC's.
#[test]
fn the_drc_test_says_what_fails() {
    use drc_proto::drc::{Rule, Violation};
    use drc_report_rust_proto::ledare::{DrcDeck, DrcRule, GuidelineOrigin};
    use signoff_rust_proto::ledare::PackageGuidelines;
    let at = directory("drc_test");
    let mut answers_file = Signoff::default();
    *answers_file.package_guidelines.get_or_insert_default() = PackageGuidelines {
        redundant_cuts: vec!["RC.1".into()],
        ..Default::default()
    };
    let descriptor = Pdk {
        name: "toy".into(),
        ..Default::default()
    };
    std::fs::write(at.join("toy.binpb"), descriptor.encode_to_vec()).unwrap();
    std::fs::write(at.join("toy_signoff.binpb"), answers_file.encode_to_vec()).unwrap();
    let pdk_manifest = at.join("toy_manifest.binpb");
    std::fs::write(
        &pdk_manifest,
        PdkManifest {
            name: "toy".into(),
            path_kind: PathKind::RLOCATION_PATH.into(),
            descriptor: "_main/pdks/toy/toy.binpb".into(),
            signoff: "_main/pdks/toy/toy_signoff.binpb".into(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let manifest = at.join("MANIFEST");
    std::fs::write(
        &manifest,
        format!(
            "_main/pdks/toy/toy_manifest.binpb {}\n\
             _main/pdks/toy/toy.binpb {}\n\
             _main/pdks/toy/toy_signoff.binpb {}\n",
            pdk_manifest.display(),
            at.join("toy.binpb").display(),
            at.join("toy_signoff.binpb").display()
        ),
    )
    .unwrap();
    let report = |violations: i64| DrcReport {
        cell: "inv".into(),
        pdk: "toy".into(),
        violations,
        decks: vec![DrcDeck {
            kind: catalogue::KLAYOUT_DRC.into(),
            deck: "toy.drc".into(),
            options: vec!["feol=true".into()],
            violations,
            rules: vec![DrcRule {
                name: "M1.1".into(),
                description: "width".into(),
                violations,
                ..Default::default()
            }],
            ..Default::default()
        }],
        guidelines: vec![Rule {
            name: "rc".into(),
            guideline: "RC.1".into(),
            kind: 1.into(),
            violations: vec![Violation::default()],
            ..Default::default()
        }],
        guideline_findings: 1,
        guideline_origins: vec![GuidelineOrigin::default()],
        ..Default::default()
    };
    let files = at.join("files");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(
        files.join("drc.lyrdb"),
        "<report-database><categories><category><name>M1.1</name></category></categories>\
         </report-database>",
    )
    .unwrap();
    for (violations, passes) in [(2, false), (0, true)] {
        let path = at.join(format!("report_{violations}.binpb"));
        std::fs::write(&path, report(violations).encode_to_vec()).unwrap();
        let args = tests_program::command::parse(
            "answers_reading",
            crate::ANSWERS,
            &[
                "drc".to_string(),
                format!("--report={}", path.display()),
                "--pdk-manifest=_main/pdks/toy/toy_manifest.binpb".to_string(),
                format!("--files={}", files.display()),
            ],
        )
        .expect("parsed");
        let outputs = directory(&format!("drc_outputs_{violations}"));
        let mut out = Vec::new();
        let passed = with_manifest(&manifest, || drc(&args, &outputs, &mut out)).expect("judged");
        let said = String::from_utf8(out).unwrap();
        assert_eq!(passed, passes, "{said}");
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(
            lines[1],
            format!("DRC of inv on toy: {violations} violation(s)")
        );
        assert_eq!(
            lines[2],
            format!("  klayout_drc toy.drc feol=true: {violations}")
        );
        assert!(
            lines[3].starts_with("    ") && lines[3].contains("M1.1"),
            "{said}"
        );
        assert_eq!(
            said.contains("Where each violation is: drc/drc.lyrdb in the test's outputs"),
            violations != 0,
            "{said}"
        );
        assert!(!said.contains("RC.1"), "{said}");
    }
    // A listing of a hazard's key, which the catalogue names, read; a
    // sign-off report given read, and refused where it names no cell.
    let listing = at.join("antenna.binpb");
    std::fs::write(
        &listing,
        exceptions_rust_proto::ledare::CheckExceptions {
            check: "antenna".into(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let unnamed = at.join("signoff.binpb");
    std::fs::write(&unnamed, b"").unwrap();
    let path = at.join("report_0.binpb");
    let run = |extra: &[String]| {
        let mut argv = vec![
            "drc".to_string(),
            format!("--report={}", path.display()),
            "--pdk-manifest=_main/pdks/toy/toy_manifest.binpb".to_string(),
            format!("--files={}", files.display()),
        ];
        argv.extend_from_slice(extra);
        let args = tests_program::command::parse("answers_reading", crate::ANSWERS, &argv)
            .expect("parsed");
        let outputs = directory("drc_outputs_more");
        with_manifest(&manifest, || drc(&args, &outputs, &mut Vec::new()))
    };
    assert_eq!(
        run(&[format!("--listed=antenna|{}", listing.display())]),
        Ok(true)
    );
    let named = unnamed.display().to_string();
    assert_eq!(
        run(&[format!("--signoff-report={named}")]),
        Err(Raised::new(
            "ValueError",
            format!("{named} is no SignoffReport: it names no cell")
        ))
    );

    // Malformed report 1: rule counts summing past i64::MAX print the rules
    // and report the count mismatch without panicking.
    let overflow_report = DrcReport {
        cell: "inv".into(),
        pdk: "toy".into(),
        violations: 1,
        decks: vec![DrcDeck {
            kind: catalogue::KLAYOUT_DRC.into(),
            deck: "toy.drc".into(),
            violations: 1,
            rules: vec![
                DrcRule {
                    name: "M1.1".into(),
                    description: "width".into(),
                    violations: i64::MAX,
                    ..Default::default()
                },
                DrcRule {
                    name: "M1.2".into(),
                    description: "space".into(),
                    violations: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let overflow_path = at.join("report_overflow.binpb");
    std::fs::write(&overflow_path, overflow_report.encode_to_vec()).unwrap();
    let overflow_args = tests_program::command::parse(
        "answers_reading",
        crate::ANSWERS,
        &[
            "drc".to_string(),
            format!("--report={}", overflow_path.display()),
            "--pdk-manifest=_main/pdks/toy/toy_manifest.binpb".to_string(),
            format!("--files={}", files.display()),
        ],
    )
    .expect("parsed");
    let mut overflow_out = Vec::new();
    let overflow_passed = with_manifest(&manifest, || {
        drc(
            &overflow_args,
            &directory("drc_outputs_overflow"),
            &mut overflow_out,
        )
    })
    .expect("judged without panicking");
    assert!(!overflow_passed);
    let overflow_said = String::from_utf8(overflow_out).unwrap();
    assert!(
        overflow_said.contains("DRC of inv on toy: 1 violation(s)"),
        "{overflow_said}"
    );
    assert!(
        overflow_said.contains("The DRC check fails:"),
        "{overflow_said}"
    );
    assert!(
        overflow_said.contains("the report counts "),
        "{overflow_said}"
    );

    // Malformed report 2: an unknown deck kind after a valid deck streams the
    // header and earlier valid deck's lines before raising ValueError.
    let unknown_deck_report = DrcReport {
        cell: "inv".into(),
        pdk: "toy".into(),
        violations: 1,
        decks: vec![
            DrcDeck {
                kind: catalogue::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                violations: 1,
                rules: vec![DrcRule {
                    name: "M1.1".into(),
                    description: "width".into(),
                    violations: 1,
                    ..Default::default()
                }],
                ..Default::default()
            },
            DrcDeck {
                kind: 99.into(),
                deck: "bogus.drc".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let unknown_path = at.join("report_unknown_deck.binpb");
    std::fs::write(&unknown_path, unknown_deck_report.encode_to_vec()).unwrap();
    let unknown_args = tests_program::command::parse(
        "answers_reading",
        crate::ANSWERS,
        &[
            "drc".to_string(),
            format!("--report={}", unknown_path.display()),
            "--pdk-manifest=_main/pdks/toy/toy_manifest.binpb".to_string(),
            format!("--files={}", files.display()),
        ],
    )
    .expect("parsed");
    let mut unknown_out = Vec::new();
    let unknown_err = with_manifest(&manifest, || {
        drc(
            &unknown_args,
            &directory("drc_outputs_unknown_deck"),
            &mut unknown_out,
        )
    })
    .unwrap_err();
    assert_eq!(unknown_err.class, "ValueError");
    let unknown_said = String::from_utf8(unknown_out).unwrap();
    assert!(
        unknown_said.contains("DRC of inv on toy: 1 violation(s)"),
        "{unknown_said}"
    );
    assert!(
        unknown_said.contains("  klayout_drc toy.drc: 1"),
        "{unknown_said}"
    );
    assert!(unknown_said.contains("M1.1"), "{unknown_said}");
}
