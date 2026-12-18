// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The consistency of a table's data with its words, on lines made up for
//! it: each kind of sentence and each family's structure held to its words,
//! and a structure that its words don't say, changed by hand, found.

use signoff_table_rust_proto::ledare::signoff::table::{Basis, Family, Rating, Sentence};

use super::*;
use crate::lines::{Slot, lvs_line};
use crate::render::{ESTIMATES_INTRO, INTRO, OWN_TRANSIENTS_INTRO};
use crate::table::process_table;
use crate::words::{failing, single};
use crate::worst::{Of, Worst, at_worst};

fn lvs() -> lvs_report_rust_proto::ledare::LvsReport {
    lvs_report_rust_proto::ledare::LvsReport {
        netlists_match: true,
        properties_match: true,
        ..Default::default()
    }
}

/// A table of one process, its parts of `slots`, as the crate makes it.
fn table_of(slots: &[Slot]) -> SignoffTable {
    let processes = vec![process_table("sky130A", slots)];
    let intro = crate::render::introduction(&processes);
    SignoffTable {
        target: "//t:t_signoff_table".into(),
        block: "//t:t".into(),
        processes,
        introduction: intro,
        ..Default::default()
    }
}

/// The data's words against its structure.
#[test]
fn the_datas_consistency() {
    let table = table_of(&[Slot::line(lvs_line(&lvs()))]);
    assert_eq!(consistent(&table), Vec::<String>::new());
    let mut broken = table.clone();
    broken.introduction.push(ESTIMATES_INTRO.into());
    let wrong = &mut broken.processes[0].parts[0].lines[0];
    wrong.result = "Devices match".into();
    wrong.resting = "against the PDK package's rough estimate".into();
    wrong.basis = Basis::GUIDELINE.into();
    wrong.rating = Rating::RATING_UNSPECIFIED.into();
    let found = consistent(&broken);
    for problem in [
        "its introduction isn't its lines'",
        "its heading's counts aren't its lines'",
        "its basis isn't its part's",
        "its result isn't its sentences joined",
        "its flags aren't its resting's",
        "it doesn't render",
    ] {
        assert!(
            found.iter().any(|p| p.contains(problem)),
            "{problem}: {found:?}"
        );
    }
    assert_eq!(found.len(), 6, "{found:?}");
}

/// `SignoffTable.introduction` must match what the lines' flags give:
/// missing, extra, reordered or altered sentences each fail `consistent`.
#[test]
fn the_datas_introduction_is_its_lines() {
    let base = table_of(&[Slot::line(lvs_line(&lvs()))]);
    assert_eq!(base.introduction, [INTRO]);
    assert_eq!(consistent(&base), Vec::<String>::new());

    // Cleared introduction fails both the introduction check and render.
    let mut empty = base.clone();
    empty.introduction.clear();
    let found = consistent(&empty);
    assert!(
        found
            .iter()
            .any(|p| p.contains("its introduction isn't its lines'")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|p| p.contains("it doesn't render")),
        "{found:?}"
    );

    // Extra conditional sentence when no line rests on a figure fails.
    let mut extra = base.clone();
    extra.introduction.push(ESTIMATES_INTRO.into());
    assert_eq!(
        consistent(&extra),
        ["its introduction isn't its lines'".to_string()]
    );

    // Altered sentence fails.
    let mut altered = base.clone();
    altered.introduction[0].push('!');
    assert_eq!(
        consistent(&altered),
        ["its introduction isn't its lines'".to_string()]
    );

    // Line resting on an estimate and on own transients requires all three
    // sentences in order; dropping either fails.
    let mut est_and_own = lvs_line(&lvs());
    est_and_own.resting =
        "against the PDK package's rough estimate; transients against the block's own figure"
            .into();
    let full = table_of(&[Slot::line(est_and_own)]);
    assert_eq!(
        full.introduction,
        [INTRO, ESTIMATES_INTRO, OWN_TRANSIENTS_INTRO]
    );
    assert_eq!(consistent(&full), Vec::<String>::new());

    let mut missing_own = full.clone();
    missing_own.introduction.pop();
    assert_eq!(
        consistent(&missing_own),
        ["its introduction isn't its lines'".to_string()]
    );

    let mut swapped = full.clone();
    swapped.introduction.swap(1, 2);
    assert_eq!(
        consistent(&swapped),
        ["its introduction isn't its lines'".to_string()]
    );
}

/// A failure's words are its problems'.
#[test]
fn a_failures_words() {
    let line = failing("LVS", "x", &["a".to_string(), "b".to_string()]);
    assert_eq!(sentence_problems(&line), Vec::<String>::new());
    let mut changed = line.clone();
    changed.sentences[0].words = "Fails: a, b".into();
    assert_eq!(
        sentence_problems(&changed),
        ["its failure's words aren't its problems'"]
    );
}

/// A worst's sentence in each of table.py's four forms is consistent, its
/// words apart from its least; a structure that its words don't say, or a
/// least said otherwise than its form says it, is not.
#[test]
fn a_worsts_words_and_its_least() {
    let worst = Worst {
        top: "1.1".into(),
        value: 1.06,
        items: vec!["M1".into(), "M2".into()],
        within: vec!["M2".into()],
    };
    let said = |of: &Of| -> Line { single("Tap distance", "x", at_worst(&worst, of), Rating::OK) };
    for of in [
        Of::words("its limit"),
        Of::figure("1.95 V", 1.95, "V"),
        Of::least_figure("3 %", 3.0, "%"),
        Of::least_words("their figures"),
    ] {
        assert_eq!(
            sentence_problems(&said(&of)),
            Vec::<String>::new(),
            "{of:?}"
        );
    }
    fn structure(line: &mut Line) -> &mut WorstData {
        match &mut line.sentences[0].of {
            Some(Says::Worst(worst)) => worst,
            _ => panic!("a worst"),
        }
    }
    let problems = |mut line: Line, change: &dyn Fn(&mut WorstData)| -> Vec<String> {
        change(structure(&mut line));
        sentence_problems(&line)
    };
    // "at least " said of a figure that isn't a least.
    let found = problems(said(&Of::least_figure("3 %", 3.0, "%")), &|w| {
        w.least = false
    });
    assert!(
        found.iter().any(|p| p.contains("isn't a least")),
        "{found:?}"
    );
    // A least of one figure not said "at least ".
    let found = problems(said(&Of::figure("1.95 V", 1.95, "V")), &|w| w.least = true);
    assert!(found.iter().any(|p| p.contains("not said")), "{found:?}");
    // Its words other than its structure's: a figure, an item, a ratio.
    for change in [
        &(|w: &mut WorstData| w.figure_words = "2 V".into()) as &dyn Fn(&mut WorstData),
        &|w| w.items.push("M3".into()),
        &|w| w.ratio_words = "1.2".into(),
    ] {
        let found = problems(said(&Of::figure("1.95 V", 1.95, "V")), change);
        assert!(
            found.iter().any(|p| p.contains("words aren't")),
            "{found:?}"
        );
    }
    let found = problems(said(&Of::words("its limit")), &|w| w.ratio = 0.5);
    assert!(
        found.iter().any(|p| p.contains("rounded ratio")),
        "{found:?}"
    );
    let found = problems(said(&Of::words("its limit")), &|w| {
        w.within = vec!["M9".into()]
    });
    assert!(
        found.iter().any(|p| p.contains("among its items")),
        "{found:?}"
    );
}

/// A worst whose ratio has no words, as `ratio` refuses a NaN, is
/// inconsistent, though its words are its structure's.
#[test]
fn a_worst_of_a_ratio_without_words_fails() {
    let worst = Worst {
        top: "1".into(),
        value: f64::NAN,
        items: vec!["M1".into()],
        within: vec![],
    };
    let line = single(
        "Test",
        "x",
        at_worst(&worst, &Of::words("their figures")),
        Rating::OK,
    );
    let found = consistent(&table_of(&[Slot::line(line)]));
    assert!(
        found.iter().any(|p| p.contains("has no words")),
        "{found:?}"
    );
}

/// An acceptance of the exceptions file whose structure differs from its
/// words is inconsistent: its reason, an item's bound, or that bound's
/// words changed.
#[test]
fn an_acceptances_structure_is_its_words() {
    let mut entries: listing::Dict<listing::Entry> = listing::Dict::new();
    for (item, at_most) in [("M1", Some(1.1)), ("M2", Some(1.1)), ("M3", None)] {
        entries.set(
            item,
            listing::Entry {
                why: "accepted reason".into(),
                at_most,
            },
        );
    }
    let detail = std::collections::HashMap::from([("M2".to_string(), "kicked".to_string())]);
    let sentence = crate::accepts::accepts(&entries, &detail, false, "")
        .expect("accepted")
        .remove(0);
    let line = |sentence: Sentence| single("Test", "x", sentence, Rating::NOT_OK);
    assert_eq!(
        sentence_problems(&line(sentence.clone())),
        Vec::<String>::new()
    );
    fn item<'a>(acceptance: &'a mut Acceptance, name: &str) -> &'a mut AcceptedItem {
        acceptance
            .items
            .iter_mut()
            .find(|item| item.item == name)
            .expect("an item")
    }
    let changes: [&dyn Fn(&mut Acceptance); 5] = [
        &|a| a.why = "another reason".into(),
        &|a| item(a, "M1").at_most = Some(9.0),
        &|a| item(a, "M3").at_most = Some(1.1),
        &|a| item(a, "M2").bound_words = "at most 9".into(),
        &|a| item(a, "M2").detail = String::new(),
    ];
    for change in changes {
        let mut changed = sentence.clone();
        let Some(Says::Acceptance(acceptance)) = &mut changed.of else {
            panic!("an acceptance")
        };
        change(acceptance);
        assert!(
            !sentence_problems(&line(changed)).is_empty(),
            "a changed acceptance passed"
        );
    }
    let least = crate::accepts::accepts(&entries, &detail, true, "")
        .expect("accepted")
        .remove(0);
    assert_eq!(sentence_problems(&line(least)), Vec::<String>::new());
    let counted = crate::accepts::accepts(&entries, &detail, false, "U")
        .expect("accepted")
        .remove(0);
    assert_eq!(sentence_problems(&line(counted)), Vec::<String>::new());
}

/// A listing that marks the block unfinished, and what the spec refuses,
/// are inconsistent where their words aren't their structure's.
#[test]
fn an_unfinishing_and_a_refusal_are_their_words() {
    let refusal = crate::words::refusals("no state", "").remove(0);
    let unfinishing = crate::words::sentence(
        "Listing it marks the block unfinished: no other block can use it".into(),
        signoff_table_rust_proto::ledare::signoff::table::Unfinishing::default(),
    );
    for sentence in [&refusal, &unfinishing] {
        let line = single("Test", "x", sentence.clone(), Rating::OK);
        assert_eq!(sentence_problems(&line), Vec::<String>::new());
        let mut changed = sentence.clone();
        changed.words = changed.words.replace("no", "No");
        let line = single("Test", "x", changed, Rating::OK);
        assert_eq!(sentence_problems(&line).len(), 1);
    }
}

/// An acceptance of a 0 and a -0 for one reason is one clause, its bound
/// the first's in words, "(each at most 0)", as `accepts` and `_accepts`
/// write it, either sign first; an item of the clause whose bound in words
/// is another's isn't.
#[test]
fn an_acceptance_of_both_signed_zeros() {
    for (first, second) in [(0.0, -0.0), (-0.0, 0.0)] {
        let mut entries: listing::Dict<listing::Entry> = listing::Dict::new();
        for (item, at_most) in [("M1", first), ("M2", second)] {
            entries.set(
                item,
                listing::Entry {
                    why: "same reason".into(),
                    at_most: Some(at_most),
                },
            );
        }
        let sentence = crate::accepts::accepts(&entries, &Default::default(), false, "")
            .expect("accepted")
            .remove(0);
        let words = format!(
            "Accepts `M1` and `M2` (each {}): same reason",
            crate::accepts::bound(first, false, "").expect("a bound")
        );
        assert_eq!(sentence.words, words);
        let line = single("Test", "x", sentence.clone(), Rating::NOT_OK);
        assert_eq!(sentence_problems(&line), Vec::<String>::new());
        let mut changed = sentence;
        let Some(Says::Acceptance(acceptance)) = &mut changed.of else {
            panic!("an acceptance")
        };
        acceptance.items[1].bound_words = "at most 1".into();
        let line = single("Test", "x", changed, Rating::NOT_OK);
        assert_eq!(sentence_problems(&line).len(), 1);
    }
}

/// What the spec's checks leave out marks the block unfinished in the spec
/// line's words, "Leaving them out ...", and a listing in `_unfinished`'s;
/// each kind's words, not the other's.
#[test]
fn the_specs_unfinishing() {
    use signoff_table_rust_proto::ledare::signoff::table::Unfinishing;
    let leaving = "Leaving them out marks the block unfinished: no other block can use it";
    let listing = "Listing them marks the block unfinished: no other block can use it";
    for (check, words, right) in [
        ("unsimulated", leaving, true),
        ("unsimulated", listing, false),
        ("drc", listing, true),
        ("drc", leaving, false),
    ] {
        let sentence = crate::words::sentence(
            words.into(),
            Unfinishing {
                check: check.into(),
                ..Default::default()
            },
        );
        let line = single("Test", "x", sentence, Rating::OK);
        assert_eq!(
            sentence_problems(&line).is_empty(),
            right,
            "{check}: {words}"
        );
    }
}

/// What MR 4's families' block and the items' contract find of a line, in
/// that order (`contract_problems`, `drc_family_problems`).
fn drc_family_and_contract(line: &Line) -> Vec<String> {
    let mut found = contract_of(line);
    found.extend(drc_family_problems(line));
    found
}

/// MR 4's families' structure: DRC's "What checked it" its decks' words, a
/// guideline deck output's its ID's and purposes', and a count's
/// acceptance its count's words and its items'.
#[test]
fn the_drc_familys_structure() {
    use signoff_table_rust_proto::ledare::signoff::table::{CheckedBy, Deck, sentence::Of};
    let deck = Deck {
        tool: "KLayout's".into(),
        deck: "sky130A_mr.drc".into(),
        options: vec!["feol=true".into()],
        ..Default::default()
    };
    let drc = Line {
        family: Family::DRC.into(),
        checked_by: CheckedBy {
            decks: vec![deck],
            ..Default::default()
        }
        .into(),
        ..single(
            "DRC",
            "KLayout's `sky130A_mr.drc` with `feol=true`",
            crate::words::note("No violations"),
            Rating::OK,
        )
    };
    assert_eq!(drc_family_problems(&drc), Vec::<String>::new());
    let moved = Line {
        by: "KLayout's `sky130A_mr.drc`".into(),
        ..drc
    };
    assert_eq!(
        drc_family_problems(&moved),
        ["its \"What checked it\" isn't its decks'"]
    );
    let stated = signoff_table_rust_proto::ledare::signoff::table::Item {
        over: true,
        accepted_by: "least_widths".into(),
        accepted: "measured".into(),
        ..Default::default()
    };
    let g13 = Line {
        family: Family::G13.into(),
        key: "g13".into(),
        items: vec![stated.clone(), stated],
        ..single(
            "Relaxed metal line width",
            "x",
            crate::relaxed::counted("least_widths", 2, "measured"),
            Rating::NOT_FOLLOWED,
        )
    };
    assert_eq!(drc_family_and_contract(&g13), Vec::<String>::new());
    let mut miscounted = g13.clone();
    if let Some(Of::Acceptance(accepted)) = &mut miscounted.sentences[0].of {
        accepted.count = 3;
    }
    assert_eq!(
        drc_family_and_contract(&miscounted),
        [
            "its acceptance doesn't count its items",
            "its acceptance's words aren't its structure's",
        ]
    );
    // An item's statement in its detail, a code, as G13's items carried it
    // before the items' contract, isn't what accepts it.
    let mut coded = g13.clone();
    for item in &mut coded.items {
        item.detail = std::mem::take(&mut item.accepted_by);
    }
    let found = drc_family_and_contract(&coded);
    assert!(
        found.contains(&"its acceptance doesn't count its items".to_string())
            && found.contains(&"its item `` isn't of its line's kinds, or accepted so".to_string()),
        "{found:?}"
    );
    let package = Line {
        family: Family::PACKAGE_GUIDELINE.into(),
        checked_by: CheckedBy {
            deck_guideline: "DF.1b".into(),
            ..Default::default()
        }
        .into(),
        ..single(
            "Diffusion resistor width",
            "The DRC package's guideline deck (DF.1b); for reliability",
            crate::words::note("No findings"),
            Rating::OK,
        )
    };
    assert_eq!(
        drc_family_problems(&package),
        ["its \"What checked it\" isn't its ID's and purposes'"]
    );
}

/// `consistent` refuses a G13 item that isn't a least's comparison of its
/// figure, or that the acceptance counting it doesn't name, and a DRC item
/// without its listing's bound (the review of MR 4, cases 1 and 2).
#[test]
fn the_drc_familys_items() {
    use cell_rust_proto::ledare::RelaxedKind;
    use report_rust_proto::ledare::{G13LineFinding, SignoffReport};
    let report = SignoffReport {
        g13_lines: vec![G13LineFinding {
            net: "clk".into(),
            layer: "m3".into(),
            target_width_nm: 310,
            drawn_width_nm: 280,
            kind: RelaxedKind::RELAXED_WIDTH.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let decline: guidelines::Decline = ("G13".into(), vec![("G13_m3".into(), 1)], "load".into());
    let line = crate::relaxed::g13_line(
        &report,
        &[decline],
        10,
        "a range",
        RelaxedKind::RELAXED_WIDTH,
    )
    .expect("a kind");
    assert_eq!(drc_family_and_contract(&line), Vec::<String>::new());
    // The item as the reviewed commit made it.
    let mut old = line.clone();
    let item = &mut old.items[0];
    (
        item.least,
        item.ratio,
        item.over,
        item.accepted,
        item.accepted_by,
    ) = (false, 0.0, false, String::new(), String::new());
    assert_eq!(
        drc_family_and_contract(&old),
        [
            "its acceptance doesn't count its items",
            "its item `clk` isn't a least's comparison of its figure",
        ]
    );
    // A DRC item whose listing states a bound that it lacks.
    let mut entries = listing::Dict::new();
    entries.set(
        "M1.1",
        listing::Entry {
            why: "accepted".into(),
            at_most: Some(1.25),
        },
    );
    let mut listed_entries = listing::Dict::new();
    listed_entries.set("drc", entries);
    let listed = crate::inputs::Listed {
        listed_entries,
        ..Default::default()
    };
    let sentences =
        crate::accepts::listing("drc", &listed, &Default::default(), false).expect("a listing");
    let mut drc = Line {
        family: Family::DRC.into(),
        items: vec![signoff_table_rust_proto::ledare::signoff::table::Item {
            item: "M1.1".into(),
            over: true,
            accepted_by: KNOWN_VIOLATION.into(),
            accepted: "accepted".into(),
            at_most: Some(1.25),
            ..Default::default()
        }],
        ..crate::words::line("DRC", "", sentences, Rating::NOT_OK)
    };
    assert_eq!(drc_family_and_contract(&drc), Vec::<String>::new());
    drc.items[0].at_most = None;
    assert_eq!(
        drc_family_problems(&drc),
        ["its item `M1.1` isn't accepted as its listing says"]
    );
    // An item that its listing names, of its reason and bound, but that
    // doesn't say what accepts it.
    drc.items[0].at_most = Some(1.25);
    drc.items[0].accepted_by.clear();
    assert_eq!(
        drc_family_and_contract(&drc),
        [
            "its item `M1.1` carries what accepts it, but nothing accepts it",
            "its item `M1.1` has a bound of no entry's",
            "its item `M1.1` isn't accepted as its listing says",
        ]
    );
    // A failing rule that isn't over.
    drc.items[0].accepted_by = KNOWN_VIOLATION.into();
    drc.items[0].over = false;
    assert_eq!(
        drc_family_problems(&drc),
        ["its item `M1.1` isn't of its line's kinds, or accepted so"]
    );
}

/// The re-check of MR 4's review fixes: a G13 line that mixes statements,
/// outcomes and a decline, and one of a drawn width of 0, are consistent;
/// a DRC item's NaN bound, copied from its listing, is accepted; and a
/// later duplicate of an accepted item that its listing doesn't say is
/// refused, as the first is.
#[test]
fn the_drc_familys_items_rechecked() {
    use cell_rust_proto::ledare::{RelaxedExplanation, RelaxedKind};
    use report_rust_proto::ledare::{G13LineFinding, SignoffReport};
    let finding = |explanation: RelaxedExplanation, why: &str, drawn: i64| G13LineFinding {
        net: "clk".into(),
        layer: "m3".into(),
        explanation: explanation.into(),
        why: why.into(),
        kind: RelaxedKind::RELAXED_WIDTH.into(),
        target_width_nm: 310,
        drawn_width_nm: drawn,
        ..Default::default()
    };
    let report = SignoffReport {
        g13_lines: vec![
            finding(
                RelaxedExplanation::RELAXED_EXPLANATION_STATED,
                "measured",
                280,
            ),
            finding(
                RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME,
                "no room",
                280,
            ),
            finding(RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED, "", 0),
            finding(
                RelaxedExplanation::RELAXED_EXPLANATION_STATED,
                "measured",
                300,
            ),
        ],
        ..Default::default()
    };
    let decline: guidelines::Decline = ("G13".into(), vec![("G13_m3".into(), 1)], "load".into());
    let line = crate::relaxed::g13_line(
        &report,
        &[decline],
        10,
        "a range",
        RelaxedKind::RELAXED_WIDTH,
    )
    .expect("a kind");
    assert_eq!(drc_family_and_contract(&line), Vec::<String>::new());
    let mut miscounted = line.clone();
    miscounted.items[3].accepted = "other".into();
    assert_eq!(
        drc_family_and_contract(&miscounted),
        ["its acceptance doesn't count its items"]
    );

    let listed_line = |at_most: Option<f64>| {
        let mut entries = listing::Dict::new();
        entries.set(
            "M1.1",
            listing::Entry {
                why: "accepted".into(),
                at_most,
            },
        );
        let mut listed_entries = listing::Dict::new();
        listed_entries.set("drc", entries);
        let listed = crate::inputs::Listed {
            listed_entries,
            ..Default::default()
        };
        let sentences =
            crate::accepts::listing("drc", &listed, &Default::default(), false).expect("a listing");
        let item = signoff_table_rust_proto::ledare::signoff::table::Item {
            item: "M1.1".into(),
            over: true,
            accepted_by: KNOWN_VIOLATION.into(),
            accepted: "accepted".into(),
            at_most,
            ..Default::default()
        };
        Line {
            family: Family::DRC.into(),
            items: vec![item.clone(), item],
            ..crate::words::line("DRC", "", sentences, Rating::NOT_OK)
        }
    };
    let nan = listed_line(Some(f64::NAN));
    assert!(nan.result.contains("(each at most nan)") || nan.result.contains("at most nan"));
    assert_eq!(drc_family_and_contract(&nan), Vec::<String>::new());
    let mut duplicate = listed_line(Some(1.25));
    assert_eq!(drc_family_and_contract(&duplicate), Vec::<String>::new());
    duplicate.items[1].at_most = Some(2.0);
    assert_eq!(
        drc_family_problems(&duplicate),
        ["its item `M1.1` isn't accepted as its listing says"]
    );
}

/// MR 5's block: a sign-off hazard's line as `signoff_line` composes it is
/// consistent, and one whose structure says other than its words isn't;
/// and the PDK's omissions on DRC's line read "<what> <reason>", which the
/// block holds of DRC's line alone (signoff.rs' tests hold each of the
/// family's checks).
#[test]
fn a_sign_off_hazards_structure_and_drc_s_omissions() {
    use report_rust_proto::ledare::{SignoffReport, StatedMatchedCuts};
    use signoff_rust_proto::ledare::Omission;

    let report = SignoffReport {
        pdk: "sky130A".into(),
        checked: vec!["matched_cuts".into()],
        stated_matched_cuts: vec![StatedMatchedCuts {
            path: "X1".into(),
            devices: vec!["X1/M1".into(), "X1/M2".into()],
            cuts: 4,
            why: "room".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let hazard = crate::signoff::signoff_line(
        "matched_cuts",
        "the manual",
        true,
        &|_| crate::signoff::Section::of(true),
        &report,
        &crate::inputs::Listed::default(),
        &crate::arguments::Block::default(),
    )
    .expect("a line");
    let omissions = crate::drc::left_out(&[Omission {
        what: "Density".into(),
        reason: "isn't checked: a die's".into(),
        ..Default::default()
    }]);
    let drc = Line {
        family: Family::DRC.into(),
        key: "drc".into(),
        ..crate::words::line("DRC", "", omissions, Rating::OK)
    };
    let ours = |found: Vec<String>| {
        found
            .into_iter()
            .filter(|p| !p.contains("\"What checked it\""))
            .collect::<Vec<_>>()
    };
    let slots = [Slot::line(hazard.clone()), Slot::line(drc.clone())];
    assert_eq!(ours(consistent(&table_of(&slots))), Vec::<String>::new());
    let mut broken = hazard;
    broken.items[0].places[0].devices[0] = "X1/M9".into();
    let mut said = drc;
    said.sentences[0].words = "Density: a die's".into();
    // An omission of another family's, matching's "`M1+M2` not checked:
    // ...", isn't held to DRC's form.
    let mut other = said.clone();
    other.family = Family::MATCHING.into();
    other.check = "Matching".into();
    let found = consistent(&table_of(&[
        Slot::line(broken),
        Slot::line(said),
        Slot::line(other),
    ]));
    for problem in [
        "Matched cuts: a statement's acceptance isn't its items'",
        "DRC: an omission isn't its words",
    ] {
        assert!(
            found.iter().any(|p| p.contains(problem)),
            "{problem}: {found:?}"
        );
    }
    assert!(
        !found.iter().any(|p| p.contains("Matching: an omission")),
        "{found:?}"
    );
}

/// Whether `consistent_changed` of `line`, changed by `change`, names
/// `problem`; and the line as composed passes the whole gate.
fn refused_changed(line: &Line, problem: &str, change: impl Fn(&mut Line)) {
    assert_eq!(
        consistent_line(line),
        Vec::<String>::new(),
        "{}",
        line.result
    );
    let found = consistent_changed(line, change);
    assert!(
        found.iter().any(|p| p.ends_with(problem)),
        "{problem}: {found:?}"
    );
}

/// The review of C1's findings 5 and 6, each through the whole gate on a
/// composed line, the words left as they are: a matching rule over beside
/// "Every rule met"; G13's outcome acceptance taken off its item; a gap
/// that stands apart not over; an alias that its family gives no item;
/// and each item naming the sentence that accepts it, two waivers of one
/// group and reason, of two drawings, each its own crossing's.
#[test]
fn the_reviews_contract_cases() {
    use matching_report_rust_proto::ledare::{
        MatchingCrossing, MatchingGroup, MatchingReport, MatchingRule, MatchingWaiver,
    };
    use report_rust_proto::ledare::{G13LineFinding, SignoffReport, StatedGap, StatedGapsAlike};

    // Matching: two drawings waived for one group and reason.
    let report = MatchingReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        groups: vec![MatchingGroup {
            name: "M1+M2".into(),
            members: vec!["M1".into(), "M2".into()],
            level: "precise".into(),
            rules: vec![MatchingRule {
                rule: "no_unrelated_conductors".into(),
                passed: true,
                crossings: ["first", "second"]
                    .iter()
                    .map(|drawing| MatchingCrossing {
                        drawing: (*drawing).into(),
                        percent: 0.5,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            waivers: ["first", "second"]
                .iter()
                .map(|drawing| MatchingWaiver {
                    drawing: (*drawing).into(),
                    why: "straps".into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let matching = crate::matching::matching_line(
        &report,
        &crate::inputs::Listed::default(),
        &crate::arguments::Block::default(),
        &[],
    )
    .expect("a line");
    let linked = crate::accepts::link(matching.clone());
    let named: Vec<Option<u32>> = linked.items[1..].iter().map(|i| i.acceptance).collect();
    assert_eq!(named, [Some(1), Some(2)], "{}", linked.result);
    refused_changed(
        &matching,
        "names a sentence that doesn't accept it",
        |l: &mut Line| {
            let (a, b) = (l.items[1].acceptance, l.items[2].acceptance);
            l.items[1].acceptance = b;
            l.items[2].acceptance = a;
        },
    );
    refused_changed(&matching, "names a sentence that doesn't accept it", |l| {
        l.items[1].acceptance = Some(0);
    });
    refused_changed(
        &matching,
        "doesn't name the sentence that accepts it",
        |l| {
            l.items[1].acceptance = None;
        },
    );
    refused_changed(
        &matching,
        "its rule `M1+M2: no_unrelated_conductors` falls short, which its words neither accept \
         nor name",
        |l| l.items[0].over = true,
    );
    refused_changed(&matching, "which its family names no item so", |l| {
        l.items[1].accepted_as = "M3+M4".into();
    });

    // G13: an outcome, an acceptance of its count, named by its item.
    use cell_rust_proto::ledare::{RelaxedExplanation, RelaxedKind};
    let g13 = SignoffReport {
        cell: "toy".into(),
        g13_lines: vec![G13LineFinding {
            net: "vdd".into(),
            layer: "m1".into(),
            cell: "inner".into(),
            scope: "first".into(),
            explanation: RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME.into(),
            why: "kept".into(),
            kind: RelaxedKind::RELAXED_WIDTH.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let g13 = crate::relaxed::g13_line(&g13, &[], 10, "source", RelaxedKind::RELAXED_WIDTH)
        .expect("a kind");
    assert_eq!(
        crate::accepts::link(g13.clone()).items[0].acceptance,
        Some(0)
    );
    refused_changed(&g13, "its acceptance doesn't count its items", |l| {
        l.items[0].accepted_by.clear();
        l.items[0].accepted.clear();
        l.items[0].acceptance = None;
    });

    // Gaps: a gap of a statement whose gaps stand apart falls short.
    let gaps = SignoffReport {
        stated_gaps_alike: vec![StatedGapsAlike {
            why: "images".into(),
            gaps: vec![
                StatedGap {
                    upper: "a".into(),
                    lower: "b".into(),
                    width: 600,
                    ..Default::default()
                },
                StatedGap {
                    upper: "c".into(),
                    lower: "d".into(),
                    width: 700,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let gaps = crate::relaxed::gaps_alike_line(&gaps);
    refused_changed(
        &gaps,
        "its statement `the block` is over where its gaps don't stand apart, or not where they do",
        |l| {
            l.items[1].over = false;
        },
    );

    // Electromigration: its entries name their layers as items do.
    let wire = |ratio: f64, x_um: f64| electromigration_report_rust_proto::ledare::WireCurrent {
        value_ma: ratio,
        limit_ma: 1.0,
        ratio,
        x_um,
        state: "idle".into(),
        figure: "average".into(),
        ..Default::default()
    };
    let em = electromigration_report_rust_proto::ledare::ElectromigrationReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: vec!["the DC state idle".into()],
        states: vec!["idle".into()],
        conditions: "tt".into(),
        no_activity: "DC".into(),
        nets: vec![electromigration_report_rust_proto::ledare::NetCurrent {
            net: "vdd".into(),
            layers: ["m1", "m2"]
                .iter()
                .map(
                    |layer| electromigration_report_rust_proto::ledare::LayerCurrent {
                        layer: (*layer).into(),
                        worst: wire(1.5, 0.0).into(),
                        over: vec![wire(1.5, 0.0)],
                        ..Default::default()
                    },
                )
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut entries = listing::Dict::new();
    for name in ["vdd: m1", "vdd: m2"] {
        entries.set(
            name,
            listing::Entry {
                why: "okay".into(),
                at_most: Some(2.0),
            },
        );
    }
    let mut listed = crate::inputs::Listed::default();
    listed.listed_entries.set("electromigration", entries);
    let em = crate::electromigration::electromigration_line(
        &em,
        "source",
        false,
        &listed,
        &crate::arguments::Block::default(),
    )
    .expect("a line");
    refused_changed(&em, "which its family names no item so", |l| {
        l.items[0].accepted_as = "vdd: m2".into();
    });
}

/// `consistent` holds `ProcessTable.unimplemented` to non-empty unique keys,
/// titles and reasons, and unconditionally refuses any findings row (normal or
/// failing) that shares a key with an unimplemented entry.
#[test]
fn consistent_validates_unimplemented_entries() {
    use signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry;

    let tap = crate::signoff::signoff_line(
        "tap_distance",
        "source",
        false,
        &|_| crate::signoff::Section::of(false),
        &report_rust_proto::ledare::SignoffReport::default(),
        &crate::inputs::Listed::default(),
        &crate::arguments::Block::default(),
    )
    .expect("tap_distance line");
    let em_fail = crate::electromigration::electromigration_line(
        &electromigration_report_rust_proto::ledare::ElectromigrationReport {
            error: "the simulation pool failed".into(),
            ..Default::default()
        },
        "source",
        false,
        &crate::inputs::Listed::default(),
        &crate::arguments::Block::default(),
    )
    .expect("failing electromigration line");
    assert!(
        em_fail
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Failure(_)))),
        "fixture must carry a Says::Failure sentence"
    );

    let base = || {
        let mut tbl = table_of(&[Slot::line(tap.clone()), Slot::line(em_fail.clone())]);
        tbl.processes[0].unimplemented = vec![UnimplementedEntry {
            key: "aging".into(),
            check: "Aging".into(),
            reason: "No aging model".into(),
            ..Default::default()
        }];
        tbl
    };
    assert_eq!(consistent(&base()), Vec::<String>::new());

    let mut empty_key = base();
    empty_key.processes[0].unimplemented[0].key.clear();
    assert!(
        consistent(&empty_key)
            .iter()
            .any(|p| p.contains("empty key"))
    );

    let mut dup = base();
    let cloned = dup.processes[0].unimplemented[0].clone();
    dup.processes[0].unimplemented.push(cloned);
    assert!(
        consistent(&dup)
            .iter()
            .any(|p| p.contains("duplicate unimplemented entry"))
    );

    let mut empty_title = base();
    empty_title.processes[0].unimplemented[0].check = "   ".into();
    assert!(
        consistent(&empty_title)
            .iter()
            .any(|p| p.contains("empty title"))
    );

    let mut empty_reason = base();
    empty_reason.processes[0].unimplemented[0].reason.clear();
    assert!(
        consistent(&empty_reason)
            .iter()
            .any(|p| p.contains("empty reason"))
    );

    let mut normal_collision = base();
    normal_collision.processes[0].unimplemented[0].key = "tap_distance".into();
    assert!(
        consistent(&normal_collision)
            .iter()
            .any(|p| p.contains("must not appear as a row among findings"))
    );

    let mut failing_collision = base();
    failing_collision.processes[0].unimplemented[0].key = "electromigration".into();
    assert!(
        consistent(&failing_collision)
            .iter()
            .any(|p| p.contains("must not appear as a row among findings"))
    );
}

#[test]
fn gate_enforces_inherited_item_contract_for_package_guidelines_and_g13() {
    use signoff_table_rust_proto::ledare::signoff::table::{Inherited, Rating, Sentence};

    let inh_proto = Inherited {
        target: "//blocks/child:child".into(),
        instances: vec!["XC".into()],
        count: 1,
        table: "../child/child_signoff.md".into(),
        ..Default::default()
    };
    let inh_sentence = Sentence {
        words: crate::signoff::inherited_words(&inh_proto),
        of: Some(Says::Inherited(Box::new(inh_proto))),
        ..Default::default()
    };
    let pkg_line = Line {
        family: Family::PACKAGE_GUIDELINE.into(),
        key: "PL.3b".into(),
        basis: signoff_table_rust_proto::ledare::signoff::table::Basis::GUIDELINE.into(),
        check: "PL.3b".into(),
        by: "The DRC package's guideline deck (PL.3b)".into(),
        checked_by: CheckedBy {
            deck_guideline: "PL.3b".into(),
            ..Default::default()
        }
        .into(),
        result: inh_sentence.words.clone(),
        rating: Rating::NOT_FOLLOWED.into(),
        sentences: vec![inh_sentence],
        joined: true,
        items: vec![Item {
            item: "PL.3b_LV".into(),
            detail: "block".into(),
            over: true,
            accepted_by: "inherited".into(),
            places: vec![Place {
                cell: "XC".into(),
                child: "//blocks/child:child".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(consistent_line(&pkg_line), Vec::<String>::new());

    // Mutating places to empty, adding non-empty frame, or dropping child fails gate.
    let no_places = consistent_changed(&pkg_line, |l| l.items[0].places.clear());
    assert!(!no_places.is_empty());
    let framed = consistent_changed(&pkg_line, |l| l.items[0].places[0].frame = "child_c".into());
    assert!(!framed.is_empty());
    let no_child = consistent_changed(&pkg_line, |l| l.items[0].places[0].child.clear());
    assert!(!no_child.is_empty());
}

#[test]
fn consistent_with_lists_checks_line_bound_against_pdk_list() {
    use list_rust_proto::ledare::{CheckEntry, PdkList};

    let custom_list = PdkList {
        name: "sky130A".into(),
        checks: vec![CheckEntry {
            key: "custom_figure_check".into(),
            shortfall_uses_figure: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = Line {
        family: Family::SIGNOFF.into(),
        key: "custom_figure_check".into(),
        check: "Custom figure check".into(),
        basis: signoff_table_rust_proto::ledare::signoff::table::Basis::RULE.into(),
        rating: signoff_table_rust_proto::ledare::signoff::table::Rating::OK.into(),
        result: "None falls short".into(),
        sentences: vec![signoff_table_rust_proto::ledare::signoff::table::Sentence {
            words: "None falls short".into(),
            of: Some(Says::Note(Box::default())),
            ..Default::default()
        }],
        joined: true,
        by: "Custom rule".into(),
        checked_by: CheckedBy {
            sources: vec![signoff_table_rust_proto::ledare::signoff::table::Source {
                words: "Custom rule".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let good_slot = Slot::line_for(line.clone(), Some(&custom_list.checks[0]), true);
    let mut lists = HashMap::new();
    lists.insert("sky130A".to_string(), custom_list);
    assert_eq!(
        consistent_with_lists(&table_of(&[good_slot]), &lists),
        Vec::<String>::new()
    );

    // Without the PdkList entry, Slot::line defaults to UNREAD, which
    // consistent_with_lists catches against the PDK list.
    let wrong_slot = Slot::line(line);
    let found = consistent_with_lists(&table_of(&[wrong_slot]), &lists);
    assert!(
        found
            .iter()
            .any(|p| p.contains("doesn't match its check (RATIO) in the PDK list")),
        "{found:?}"
    );
}
