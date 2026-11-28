//! The pool checks' shared verdicts held to pool_reading.py's words on
//! reports made up for them, which the parity probe held to base's;
//! pool_reading_test.py held the binding to them until 16i-15j deleted
//! both.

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

fn sky130_report(declared: &[&str], no_activity: &str) -> Declared {
    Declared {
        cell: "block".into(),
        pdk: "sky130A".into(),
        declared: declared.iter().map(|d| (*d).to_string()).collect(),
        no_operating_point: if no_activity.is_empty() {
            ""
        } else {
            "clocked"
        }
        .into(),
        no_activity: no_activity.into(),
        unchecked: String::new(),
    }
}

#[test]
fn an_opt_out_of_electromigration_itself_is_refused_where_a_hook_is_declared() {
    let declaring = sky130_report(&["the DC state typical"], "");
    assert_eq!(
        words(opt_out_problem(
            &declaring,
            OPT_OUT.as_bytes(),
            b"its nets",
            given("logic", "", false)
        )),
        Some(
            "//t:block's unchecked names electromigration ('logic'), but its spec declares the DC \
             state typical, at which the check reads its nets: remove it from its exceptions file, \
             or, where the file's other targets keep it, narrow its entry's `target` to them"
                .to_string()
        )
    );
    assert_eq!(
        opt_out_problem(
            &declaring,
            OPT_OUT.as_bytes(),
            b"its nets",
            given("", "", false)
        ),
        None
    );
}

#[test]
fn an_opt_out_is_required_with_both_reasons_and_satisfied_by_one() {
    let refusing = sky130_report(&[], "idle");
    assert_eq!(
        words(opt_out_problem(
            &refusing,
            b"voltages",
            b"its nets",
            given("", "", false)
        )),
        Some(
            "//t:block has a spec that declares no DC state and no activity \
             (no_operating_point='clocked', no_activity='idle'), so the voltages check has \
             nothing to read: its target says so, with why, in its exceptions file, by the \
             electromigration check's opt-out, which the voltages check follows: unchecked { \
             check: \"electromigration\" target: \"block\" why: \"<why>\" }"
                .to_string()
        )
    );
    assert_eq!(
        words(opt_out_problem(
            &refusing,
            OPT_OUT.as_bytes(),
            b"its nets",
            given("", "", false)
        )),
        Some(
            "//t:block has a spec that declares no DC state and no activity \
             (no_operating_point='clocked', no_activity='idle'), so the electromigration check \
             has nothing to read: its target says so, with why, in its exceptions file: unchecked \
             { check: \"electromigration\" target: \"block\" why: \"<why>\" }"
                .to_string()
        )
    );
    let bare = sky130_report(&[], "");
    assert_eq!(
        words(opt_out_problem(
            &bare,
            b"voltages",
            b"its nets",
            given("", "", false)
        )),
        Some(
            "//t:block has no spec, so the voltages check has nothing to read: its target says \
             so, with why, in its exceptions file, by the electromigration check's opt-out, which \
             the voltages check follows: unchecked { check: \"electromigration\" target: \"block\" \
             why: \"<why>\" }"
                .to_string()
        )
    );
    assert_eq!(
        opt_out_problem(&bare, b"voltages", b"its nets", given("why", "", false)),
        None
    );
}

#[test]
fn an_opt_out_is_waived_when_unanswered_but_still_refused_with_a_hook() {
    assert_eq!(
        opt_out_problem(
            &sky130_report(&[], "idle"),
            b"voltages",
            b"its nets",
            given("", "", true)
        ),
        None
    );
    assert_eq!(
        opt_out_problem(
            &sky130_report(&[], ""),
            b"voltages",
            b"its nets",
            given("", "", true)
        ),
        None
    );
    assert_eq!(
        opt_out_problem(
            &sky130_report(&[], ""),
            b"voltages",
            b"its nets",
            given("why", "", true)
        ),
        None
    );
    assert_eq!(
        words(opt_out_problem(
            &sky130_report(&["the DC state typical"], ""),
            b"voltages",
            b"its nets",
            given("why", "", true)
        )),
        Some(
            "//t:block's unchecked names electromigration ('why'), which the voltages check \
             follows, but its spec declares the DC state typical, at which the voltages check \
             reads its nets: remove it from its exceptions file, or, where the file's other \
             targets keep it, narrow its entry's `target` to them"
                .to_string()
        )
    );
    assert_eq!(
        opt_out_problem(
            &sky130_report(&[], ""),
            b"voltages",
            b"its nets",
            given("why", "device", true)
        ),
        None
    );
}

#[test]
fn the_opt_out_verdict_refuses_a_wrong_opt_out_and_accepts_a_bare_one() {
    let declaring = sky130_report(&["the DC state typical"], "");
    let expected_own = opt_out_problem(
        &declaring,
        OPT_OUT.as_bytes(),
        b"its nets",
        given("logic", "", false),
    )
    .unwrap();
    assert_eq!(
        opt_out_verdict(
            &declaring,
            OPT_OUT.as_bytes(),
            b"its nets",
            given("logic", "", false),
            &[b"vdd: m1"],
        ),
        (Some(vec![expected_own]), None)
    );
    let expected_follow = opt_out_problem(
        &declaring,
        b"voltages",
        b"its nets",
        given("logic", "", false),
    )
    .unwrap();
    assert_eq!(
        opt_out_verdict(
            &declaring,
            b"voltages",
            b"its nets",
            given("logic", "", false),
            &[b"M1: V_GS"],
        ),
        (Some(vec![expected_follow]), None)
    );
    let bare = sky130_report(&[], "");
    assert_eq!(
        opt_out_verdict(
            &bare,
            b"voltages",
            b"its nets",
            given("a test block", "", false),
            &[],
        ),
        (Some(Vec::new()), Some(b"a test block".to_vec()))
    );
}

#[test]
fn no_concern_where_the_block_has_none_of_what_the_check_holds() {
    for declared in [&[][..], &["the DC state typical"][..]] {
        for no_check in ["", "a test block"] {
            let found = sky130_report(declared, "");
            assert_eq!(
                opt_out_problem(
                    &found,
                    b"voltages",
                    b"its nets",
                    given(no_check, "device", false),
                ),
                None,
                "{declared:?} {no_check:?}"
            );
            assert_eq!(
                opt_out_verdict(
                    &found,
                    b"voltages",
                    b"its nets",
                    given(no_check, "device", false),
                    &[b"M1: V_GS"],
                ),
                (
                    Some(vec![
                        b"the target lists M1: V_GS for voltages, but block has no device on \
                          sky130A: remove it"
                            .to_vec()
                    ]),
                    None
                ),
                "{declared:?} {no_check:?}"
            );
        }
    }
    // A PDK that answers the hazard unchecked leaves its reason.
    let mut unanswered = sky130_report(&[], "");
    unanswered.unchecked = "sky130A answers it unchecked: none".into();
    assert_eq!(
        opt_out_verdict(
            &unanswered,
            b"voltages",
            b"its nets",
            given("a test block", "device", false),
            &[],
        ),
        (Some(Vec::new()), None)
    );
}

/// Edge cases of `first_upper` (empty, uncased in Python 3.12, multi-char
/// upper-casing); `pool_first_upper_test.py` holds every Unicode scalar value
/// against CPython's `str.upper` independently through `pool_first_upper_probe`.
#[test]
fn first_upper_edge_cases() {
    assert_eq!(first_upper(""), "");
    assert_eq!(first_upper("ƛ estimate"), "ƛ estimate");
    assert_eq!(first_upper("ßharp"), "SSharp");
}

#[test]
fn a_check_s_entries_pin_and_another_check_s_file_is_refused() {
    use buffa::Message;
    use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};
    let voltages_file = CheckExceptions {
        check: "voltages".into(),
        items: vec![ExtractedItem {
            name: "M1: V_GS".into(),
            at_most: Some(1.2),
            why: "a switch".into(),
            ..Default::default()
        }],
        unchecked_why: Some("no spec".into()),
        ..Default::default()
    }
    .encode_to_vec();
    let em_file = CheckExceptions {
        check: "electromigration".into(),
        items: vec![ExtractedItem {
            name: "vdd: m1".into(),
            at_most: Some(1.2),
            why: "why".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();
    let mut read = |rlocation: &[u8]| -> Result<listing::Read, listing::Unread<()>> {
        match rlocation {
            b"voltages.binpb" => Ok((b"/runfiles/voltages.binpb".to_vec(), voltages_file.clone())),
            b"electromigration.binpb" => Ok((
                b"/runfiles/electromigration.binpb".to_vec(),
                em_file.clone(),
            )),
            other => panic!("unexpected rlocation: {other:?}"),
        }
    };
    let (entries, why) = read_listed(&[b"voltages|voltages.binpb"], "voltages", &mut read);
    assert_eq!(why, "no spec");
    assert_eq!(entries.len(), 1);
    let entry = entries.get(b"M1: V_GS").expect("M1: V_GS");
    assert_eq!(entry.why, "a switch");
    assert_eq!(entry.at_most, Some(1.2));
    assert!(entry.at_most.unwrap().is_finite());
    let (empty, why) = read_listed(&[], "voltages", &mut read);
    assert!(empty.is_empty() && why.is_empty());
    let refused = super::read(
        &[b"electromigration|electromigration.binpb"],
        "voltages",
        &mut read,
    );
    match refused {
        Err(listing::Failure::Value(msg)) => assert_eq!(
            String::from_utf8(msg).unwrap(),
            "--listed=electromigration|electromigration.binpb names 'electromigration', which \
             this test doesn't read: it reads voltages"
        ),
        Ok(_) => panic!("expected refusal for another check"),
        Err(_) => panic!("expected Failure::Value"),
    }
}
