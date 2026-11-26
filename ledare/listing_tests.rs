//! The arguments' reading held to listing.py's on arguments made up for it;
//! listing_parity in scratch holds the binding to listing.py on every block's
//! and fixture's files and on mutations of them.

use buffa::Message;
use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};

use super::*;

/// A reader of files by their rlocations, `files`, that names a file's
/// path "/runfiles/<rlocation>".
fn reader(
    files: Vec<(&'static str, Vec<u8>)>,
) -> impl FnMut(&[u8]) -> Result<Read, Unread<&'static str>> {
    move |rlocation: &[u8]| {
        files
            .iter()
            .find(|(name, _)| name.as_bytes() == rlocation)
            .map(|(name, bytes)| (format!("/runfiles/{name}").into_bytes(), bytes.clone()))
            .ok_or(Unread {
                cause: "OSError",
                words: Some(b"[Errno 2] No such file or directory".to_vec()),
            })
    }
}

fn exceptions(check: &str, items: &[(&str, &str, Option<f64>)], why: Option<&str>) -> Vec<u8> {
    CheckExceptions {
        check: check.into(),
        items: items
            .iter()
            .map(|&(name, why, at_most)| ExtractedItem {
                name: name.into(),
                why: why.into(),
                at_most,
                ..Default::default()
            })
            .collect(),
        unchecked_why: why.map(str::to_string),
        ..Default::default()
    }
    .encode_to_vec()
}

fn words<E: std::fmt::Debug>(failure: Failure<E>) -> Vec<u8> {
    match failure {
        Failure::Value(words)
        | Failure::Unreadable { words, .. }
        | Failure::Corrupt { words, .. } => words,
        Failure::Raised(error) => format!("raised {error:?}").into_bytes(),
    }
}

#[test]
fn the_listed_entries_are_each_check_s_in_order() {
    let mut read = reader(vec![
        (
            "a.binpb",
            exceptions(
                "symmetry",
                &[("M1/M2: same coupling", "why", None), ("x", "y", Some(1.5))],
                None,
            ),
        ),
        ("b.binpb", exceptions("drops", &[], Some("no DC state"))),
    ]);
    let (entries, unchecked) = listed(
        &[b"symmetry|a.binpb", b"drops|b.binpb"],
        &["drops", "symmetry", "matching"],
        &mut read,
    )
    .unwrap();
    let checks: Vec<&[u8]> = entries.items.iter().map(|(c, _)| c.as_slice()).collect();
    assert_eq!(checks, [&b"drops"[..], b"symmetry", b"matching"]);
    let symmetry = entries.get(b"symmetry").unwrap();
    assert_eq!(symmetry.len(), 2);
    assert_eq!(
        symmetry.get(b"x"),
        Some(&Entry {
            why: "y".into(),
            at_most: Some(1.5)
        })
    );
    assert_eq!(
        unchecked.get(b"drops").map(String::as_str),
        Some("no DC state")
    );
}

#[test]
fn a_listing_is_refused_in_listing_py_s_words() {
    let file = exceptions("symmetry", &[("a", "", None), ("a", "", None)], None);
    let cases: Vec<(&[u8], &[u8])> = vec![
        (b"symmetry", b"--listed=symmetry isn't <check>|<rlocation>"),
        (b"symmetry|", b"--listed=symmetry| isn't <check>|<rlocation>"),
        // An undecodable byte of the argument as it is, and as a lone
        // surrogate where the words are its repr.
        (
            b"m\x80|x",
            b"--listed=m\x80|x names 'm\\udc80', which this test doesn't read: it reads drops, symmetry",
        ),
        (
            b"drops|missing",
            b"cannot read CheckExceptions for drops from missing: [Errno 2] No such file or directory",
        ),
        (
            b"drops|bad",
            b"corrupt CheckExceptions for drops in /runfiles/bad: Error parsing message with type 'ledare.CheckExceptions'",
        ),
        (b"drops|a", b"--listed=drops|a names drops, but a is for 'symmetry'"),
        (b"symmetry|a", b"--listed=symmetry|a lists symmetry's a twice"),
    ];
    for (argument, expected) in cases {
        let mut read = reader(vec![("a", file.clone()), ("bad", vec![0xff])]);
        let found = listed(&[argument], &["symmetry", "drops"], &mut read).unwrap_err();
        assert_eq!(
            words(found),
            expected,
            "{}",
            String::from_utf8_lossy(argument)
        );
    }
    let mut twice = reader(vec![("e", exceptions("drops", &[], None))]);
    assert_eq!(
        words(listed(&[b"drops|e", b"drops|e"], &["drops"], &mut twice).unwrap_err()),
        b"--listed names drops twice"
    );
    // A reader's error that isn't an OSError is its own.
    let mut raising = |_: &[u8]| -> Result<Read, Unread<&'static str>> {
        Err(Unread {
            cause: "KeyError",
            words: None,
        })
    };
    assert!(matches!(
        listed(&[b"drops|e"], &["drops"], &mut raising),
        Err(Failure::Raised("KeyError"))
    ));
}

#[test]
fn a_parent_s_children_are_by_their_targets() {
    let mut read = reader(vec![
        (
            "c1",
            exceptions("electromigration", &[("vdd: m3", "w", None)], None),
        ),
        ("c2", exceptions("electromigration", &[], Some("nothing"))),
    ]);
    let (entries, unchecked) = listed_children(
        &[b"//a:x|electromigration|c1", b"//b:y|electromigration|c2"],
        &["electromigration"],
        &mut read,
    )
    .unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(unchecked.len(), 1);
    assert!(unchecked.get(b"//b:y").is_some());
    assert_eq!(
        words(
            listed_children(&[b"|electromigration|c1"], &["electromigration"], &mut read)
                .unwrap_err()
        ),
        b"--listed-child=|electromigration|c1 isn't <target>|<check>|<rlocation>"
    );
}

#[test]
fn the_estimates_taken_are_read_as_listing_py_reads_them() {
    let declined_found = declined(&[b"a|why", b"b|"]).unwrap();
    assert_eq!(declined_found.get(b"b").map(Vec::as_slice), Some(&b""[..]));
    assert_eq!(
        declined(&[b"a|x", b"a|y"]).unwrap_err(),
        b"--declined-estimate names a twice"
    );
    assert_eq!(
        overridden(&[b"gf|e"]).unwrap_err(),
        b"--estimate-override=gf|e isn't <pdk>|<estimate>|<why>"
    );
    // The why keeps its bars: a split of two.
    let over = overridden(&[b"gf|e|a|b"]).unwrap();
    assert_eq!(
        over.get(b"gf").unwrap().get(b"e").map(Vec::as_slice),
        Some(&b"a|b"[..])
    );
    let found = figures(&[b"gf|e||1_000", b"gf|e|peak| 2e3 "]).unwrap();
    assert_eq!(
        found.get(b"gf").unwrap().get(b"e").unwrap().get(b""),
        Some(&1000.0)
    );
    assert_eq!(
        figures(&[b"gf|e||1.2.3"]).unwrap_err(),
        b"could not convert string to float: '1.2.3'"
    );
    assert_eq!(
        figures(&[b"gf|e||1", b"gf|e||2"]).unwrap_err(),
        b"--estimate-figure names e's figure on gf twice"
    );
    assert_eq!(
        taken(&[], &[b"gf|f|own"], &[b"gf|e||1", b"gf|d||2"], b"gf").unwrap_err(),
        b"d, e on gf has a figure without its --estimate-override"
    );
    let found = taken(&[b"x|no"], &[b"gf|e|own"], &[b"gf|e||1"], b"gf").unwrap();
    assert!(found.declined.contains(b"x") && found.overridden.contains(b"e"));
    let held: Dict<bool> = {
        let mut held = Dict::new();
        held.set(b"e", false);
        held
    };
    let problems: Vec<String> = stale(&found, &held, b"voltages", b"gf")
        .into_iter()
        .map(|p| String::from_utf8(p).unwrap())
        .collect();
    assert_eq!(
        problems,
        [
            "the target overrides e on gf, but the voltages check held nothing in the block to it: remove it",
            "the target declines x on gf, which the voltages check didn't hold: remove it",
        ]
    );
}

#[test]
fn transient_figures_are_by_pdk_then_class() {
    let found = transient_figures(&[b"gf|io|1.5|0.25|the pads|ring"]).unwrap();
    let figure = found.get(b"gf").unwrap().get(b"io").unwrap();
    assert_eq!((figure.peak, figure.duty), (1.5, 0.25));
    assert_eq!(figure.why, b"the pads|ring");
    assert_eq!(
        transient_figures(&[b"gf|io|x|1|w"]).unwrap_err(),
        b"could not convert string to float: 'x'"
    );
    assert_eq!(
        transient_figures(&[b"gf|io|1|1|w", b"gf|io|1|1|w"]).unwrap_err(),
        b"--transient-figure names io on gf twice"
    );
}

#[test]
fn names_sort_by_their_code_points() {
    let mut names: Vec<&[u8]> = vec![b"\x80", "\u{e9}".as_bytes(), b"b", "\u{1F600}".as_bytes()];
    names.sort_by_key(|n| code_points(n));
    assert_eq!(
        names,
        [
            &b"b"[..],
            "\u{e9}".as_bytes(),
            b"\x80",
            "\u{1F600}".as_bytes()
        ]
    );
}
