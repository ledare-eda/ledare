//! The pool checks' shared verdicts held to pool_reading.py's words on
//! reports made up for them; pool_reading_test.py holds the binding to
//! them through pool_reading.py, and the parity probe to base's.

use super::*;

fn report(declared: &[&str], no_operating_point: &str, unchecked: &str) -> Declared {
    Declared {
        cell: "block".into(),
        declared: declared.iter().map(|d| d.to_string()).collect(),
        no_operating_point: no_operating_point.into(),
        no_activity: String::new(),
        pdk: "gf180mcuD".into(),
        unchecked: unchecked.into(),
    }
}

fn given<'a>(no_check: &'a str, absent: &'a str, unanswered: bool) -> OptOut<'a> {
    OptOut {
        target: b"//t:block",
        no_check: no_check.as_bytes(),
        absent,
        unanswered,
    }
}

fn words(bytes: Option<Bytes>) -> Option<String> {
    bytes.map(|b| String::from_utf8(b).unwrap())
}

#[test]
fn an_opt_out_is_refused_where_the_spec_declares_a_hook() {
    let declaring = report(&["the DC state typical"], "", "");
    assert_eq!(
        words(opt_out_problem(
            &declaring,
            b"voltages",
            b"its devices' terminals",
            given("logic", "", false)
        )),
        Some(
            "//t:block's unchecked names electromigration ('logic'), which the voltages check \
             follows, but its spec declares the DC state typical, at which the voltages check \
             reads its devices' terminals: remove it from its exceptions file, or, where the \
             file's other targets keep it, narrow its entry's `target` to them"
                .to_string()
        )
    );
    assert_eq!(
        words(opt_out_problem(
            &declaring,
            b"voltages",
            b"x",
            given("", "", false)
        )),
        None
    );
}

/// A str that a test's Python gives crosses as its code points, a lone
/// surrogate among them, and reaches the words as Python's did: in a repr,
/// escaped, and elsewhere as it is.
#[test]
fn a_lone_surrogate_reaches_the_words() {
    let surrogate = b"\xed\xa0\x80";
    let opted = OptOut {
        no_check: surrogate,
        ..given("", "", false)
    };
    let found = opt_out_problem(&report(&["typical"], "", ""), b"voltages", b"x", opted).unwrap();
    assert!(
        String::from_utf8_lossy(&found).contains("names electromigration ('\\ud800')"),
        "{found:?}"
    );
    let (verdict, unchecked) = opt_out_verdict(
        &report(&[], "", ""),
        b"voltages",
        b"x",
        opted,
        &[b"M\xed\xb2\x80"],
    );
    assert_eq!(
        verdict,
        Some(vec![
            b"known_violations lists M\xed\xb2\x80, which the check doesn't measure on \
              gf180mcuD: \xed\xa0\x80"
                .to_vec()
        ])
    );
    assert_eq!(unchecked.as_deref(), Some(&surrogate[..]));
}

#[test]
fn an_opt_out_is_required_where_nothing_is_declared() {
    assert_eq!(
        words(opt_out_problem(
            &report(&[], "", ""),
            OPT_OUT.as_bytes(),
            b"x",
            given("", "", false)
        )),
        Some(
            "//t:block has no spec, so the electromigration check has nothing to read: its \
             target says so, with why, in its exceptions file: unchecked { check: \
             \"electromigration\" target: \"block\" why: \"<why>\" }"
                .to_string()
        )
    );
    let refusing = report(&[], "a test block", "");
    let found = words(opt_out_problem(
        &refusing,
        b"voltages",
        b"x",
        given("", "", false),
    ))
    .unwrap();
    assert!(found.starts_with(
        "//t:block has a spec that declares no DC state and no activity \
         (no_operating_point='a test block', no_activity='')"
    ));
    assert!(
        found.contains(
            ", by the electromigration check's opt-out, which the voltages check follows: "
        )
    );
    assert_eq!(
        words(opt_out_problem(
            &refusing,
            b"voltages",
            b"x",
            given("", "", true)
        )),
        None
    );
    assert_eq!(
        words(opt_out_problem(
            &refusing,
            b"voltages",
            b"x",
            given("", "MOSFET", false)
        )),
        None
    );
    // A target without a colon is named by its last part.
    let bare = OptOut {
        target: b"//pkg/t",
        ..given("", "", false)
    };
    let found = words(opt_out_problem(&refusing, OPT_OUT.as_bytes(), b"x", bare)).unwrap();
    assert!(found.ends_with("target: \"t\" why: \"<why>\" }"), "{found}");
}

#[test]
fn the_verdict_where_the_opt_out_decides_it() {
    let bare = report(&[], "a test block", "");
    let (verdict, unchecked) = opt_out_verdict(
        &bare,
        b"voltages",
        b"x",
        given("a test block", "", false),
        &[b"M1: V_GS"],
    );
    assert_eq!(
        verdict.map(|v| v.into_iter().map(|w| String::from_utf8(w).unwrap()).collect::<Vec<_>>()),
        Some(vec![
            "known_violations lists M1: V_GS, which the check doesn't measure on gf180mcuD: a test block"
                .to_string()
        ])
    );
    assert_eq!(unchecked.as_deref(), Some(&b"a test block"[..]));
    let (verdict, unchecked) = opt_out_verdict(
        &bare,
        b"voltages",
        b"x",
        given("", "MOSFET", false),
        &[b"M1: V_GS"],
    );
    assert_eq!(
        verdict.map(|v| String::from_utf8(v[0].clone()).unwrap()),
        Some("the target lists M1: V_GS for voltages, but block has no MOSFET on gf180mcuD: remove it".to_string())
    );
    assert_eq!(unchecked, None);
    let declaring = report(&["the DC state typical"], "", "");
    assert_eq!(
        opt_out_verdict(&declaring, b"voltages", b"x", given("", "", false), &[b"a"]),
        (None, None)
    );
    let marked = report(&["the DC state typical"], "", "found nothing");
    let (verdict, _) = opt_out_verdict(&marked, b"voltages", b"x", given("", "", false), &[]);
    assert_eq!(verdict, Some(Vec::new()));
}

#[test]
fn a_check_s_entries_and_its_opt_out_are_read_of_its_file() {
    use buffa::Message;
    use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};
    let file = CheckExceptions {
        check: "voltages".into(),
        items: vec![ExtractedItem {
            name: "M1: V_GS".into(),
            why: "w".into(),
            ..Default::default()
        }],
        unchecked_why: Some("a test block, by the electromigration opt-out".into()),
        ..Default::default()
    }
    .encode_to_vec();
    let mut read = |rlocation: &[u8]| -> Result<listing::Read, listing::Unread<()>> {
        assert_eq!(rlocation, b"voltages.binpb");
        Ok((b"/runfiles/voltages.binpb".to_vec(), file.clone()))
    };
    let (entries, why) = read_listed(&[b"voltages|voltages.binpb"], "voltages", &mut read);
    assert_eq!(why, "a test block, by the electromigration opt-out");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries.get(b"M1: V_GS").map(|e| e.why.as_str()), Some("w"));
    // Of no file, nothing listed and no opt-out.
    let (entries, why) = read_listed(&[], "voltages", &mut read);
    assert!(entries.is_empty() && why.is_empty());
}

fn read_listed(
    arguments: &[&[u8]],
    check: &str,
    file: &mut listing::Reader<'_, ()>,
) -> (listing::Dict<Entry>, String) {
    match super::read(arguments, check, file) {
        Ok(found) => found,
        Err(_) => panic!("the file reads"),
    }
}
