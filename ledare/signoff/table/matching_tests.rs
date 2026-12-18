// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching test's lines, table_test.py's cases of them with their
//! inputs and expectations, the PDKs' matching figures and what their
//! sources leave out of the check, read from their builds' files: each
//! PDK's matching configuration and list, and sky130A's figures filled from
//! no estimate of the matching check's, as the PDK gives them.

use std::collections::{BTreeSet, HashMap};

use matching_report_rust_proto::ledare::{
    MatchingCrossing as Crossing, MatchingGroup as Group, MatchingRule as Rule,
    MatchingWaiver as Waiver,
};

use super::*;
use crate::arguments::Estimate;

/// What the matching lines read of a PDK: its matching figures, and what
/// its sources leave out of the check, of its list.
#[derive(Clone, Debug, Default)]
struct Pdk {
    matching: MatchingFigures,
    left_out: Vec<Omission>,
}

/// What `pdk`'s list says that its sources leave out of the matching check.
fn left_out_of(pdk: &str) -> Vec<Omission> {
    crate::pool_shared::testing::pdk_list(pdk)
        .invariant_left_out
        .iter()
        .find(|entry| entry.key == "matching")
        .map(|entry| {
            entry
                .left_out
                .iter()
                .map(|omission| Omission {
                    what: omission.what.clone(),
                    reason: omission.reason.clone(),
                    guideline: omission.guideline,
                    ..Omission::default()
                })
                .collect()
        })
        .unwrap_or_default()
}

/// gf180mcuD's, which no estimate of the matching check's fills.
fn gf180mcud() -> Pdk {
    let config: matching_config_rust_proto::ledare::MatchingConfig =
        crate::pool_shared::testing::read("GF180MCUD_MATCHING");
    Pdk {
        matching: config.matching.as_option().cloned().expect("figures"),
        left_out: left_out_of("gf180mcuD"),
    }
}

/// sky130A's own figures, as its package gives them before its estimate
/// fills them, which answer the non-minimum size by unchecked.
fn sky130a() -> Pdk {
    let config: matching_config_rust_proto::ledare::MatchingConfig =
        crate::pool_shared::testing::read("SKY130A_MATCHING");
    let mut matching = config.matching.as_option().cloned().expect("figures");
    matching.sizes = buffa::MessageField::some(signoff_rust_proto::ledare::MatchedSizes {
        answer: Some(matched_sizes::Answer::Unchecked(Box::new(
            pdk_rust_proto::ledare::Unchecked {
                reason: "SkyWater publishes no matched-pair size guideline".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    Pdk {
        matching,
        left_out: left_out_of("sky130A"),
    }
}

/// The matching lines of `report` on `pdk`, its guideline rules those that
/// its figures name.
fn matching_lines(
    report: &MatchingReport,
    pdk: &Pdk,
    listed: &Listed,
    block: &Block,
) -> Result<Vec<Line>, String> {
    let guideline_rules: Vec<String> = pdk
        .matching
        .guideline_rules
        .iter()
        .map(|rule| rule.name.clone())
        .collect();
    matching_lines_with_list(
        report,
        &pdk.matching,
        &pdk.left_out,
        &guideline_rules,
        listed,
        block,
    )
}

/// What the matching line says of `pdk`'s sources beside its rules.
fn matching_left_out(pdk: &Pdk, estimated: &[EstimatedFigure]) -> Vec<Omitted> {
    super::matching_left_out(&pdk.left_out, &pdk.matching, estimated)
}

/// What sky130A's matching line says of the non-minimum size (`_SIZES`).
const SIZES_WORDS: &str =
    "Non-minimum size isn't checked: SkyWater publishes no matched-pair size guideline";

/// What table_test.py's `_listed((), (), _UNFINISHING)` gives, or with its
/// `known` entries, `<check>|<item>|<at_most>|<why>`.
fn listed(known: &[&str]) -> Listed {
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    for line in known {
        let [check, item, at_most, why] = line.splitn(4, '|').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        let entry = Entry {
            why: why.to_string(),
            at_most: (!at_most.is_empty()).then(|| at_most.parse().unwrap()),
        };
        entries.entry(check, Dict::new).set(item, entry);
    }
    Listed {
        unfinishing: ["antenna", "drc", "postlayout", "tap_distance"]
            .iter()
            .map(|c| c.to_string())
            .collect::<BTreeSet<_>>(),
        listed_entries: entries,
        ..Listed::default()
    }
}

fn rule(name: &str, passed: bool) -> Rule {
    Rule {
        rule: name.into(),
        passed,
        ..Default::default()
    }
}

/// A report of `groups`, each without members given its name's, as the
/// check names them (`MatchingGroup.members`): "X1/M1+M2" gives "X1/M1"
/// and "X1/M2".
fn report(pdk: &str, mut groups: Vec<Group>) -> MatchingReport {
    for group in &mut groups {
        if group.members.is_empty() {
            group.members = members_named(&group.name);
        }
    }
    MatchingReport {
        cell: "toy".into(),
        pdk: pdk.into(),
        groups,
        ..Default::default()
    }
}

/// The members of the group that `name` names, as the check names them.
fn members_named(name: &str) -> Vec<String> {
    let (path, joined) = name.rsplit_once('/').unwrap_or(("", name));
    (joined.split('+'))
        .map(|member| match path {
            "" => member.to_string(),
            _ => format!("{path}/{member}"),
        })
        .collect()
}

/// The toy block's matching report (`_reports().matching`): a precise pair
/// that meets its dummies, and a group of instances, unchecked.
fn toy() -> MatchingReport {
    report(
        "sky130A",
        vec![
            Group {
                name: "M1+M2".into(),
                level: "precise".into(),
                rules: vec![rule("end_dummies", true)],
                ..Default::default()
            },
            Group {
                name: "X1+X2".into(),
                level: "moderate".into(),
                unchecked: "its members are instances".into(),
                ..Default::default()
            },
        ],
    )
}

fn block() -> Block {
    Block::default()
}

fn line_of(report: &MatchingReport, omissions: &[Omitted]) -> Line {
    matching_line(report, &listed(&[]), &block(), omissions).expect("a line")
}

fn lines_of(report: &MatchingReport, answers: &Pdk) -> HashMap<String, Line> {
    matching_lines(report, answers, &listed(&[]), &block())
        .expect("lines")
        .into_iter()
        .map(|line| (line.check.clone(), line))
        .collect()
}

fn pdks(omissions: &[Omission]) -> Vec<Omitted> {
    omissions
        .iter()
        .map(|omission| Omitted {
            omission: omission.clone(),
            whose: Some(Whose::PDK),
        })
        .collect()
}

/// table_test.py's "what a check leaves out of the PDK's sources": the
/// matching line names the guidelines that no rule of the test holds, as
/// the PDK's answers say, gf180mcuD's matched-pair guidelines; and
/// sky130A's unchecked non-minimum size.
#[test]
fn what_a_check_leaves_out_of_the_pdk_s_sources() {
    let found = line_of(&toy(), &pdks(&gf180mcud().left_out));
    assert_eq!(found.rating.as_known(), Some(Rating::OK));
    assert!(
        found
            .result
            .contains("MP.3, MP.4, MP.7, MP.8 and MP.10 state no threshold"),
        "{}",
        found.result
    );
    assert!(!found.result.contains("MP.9"));
    assert!(found.result.contains("MP.6 states no threshold"));
    assert!(!found.result.contains("Non-minimum size"));
    let sky130 = matching_left_out(&sky130a(), &[]);
    assert!(line_of(&toy(), &sky130).result.contains(SIZES_WORDS));
}

/// table_test.py's "a group without some intents is named so".
#[test]
fn a_group_without_some_intents_is_named_so() {
    let found = line_of(
        &report(
            "sky130A",
            vec![Group {
                name: "M5+M7+M8".into(),
                level: "minimal without same well".into(),
                meets: "minimal without same well".into(),
                rules: vec![rule("unit_devices", true)],
                ..Default::default()
            }],
        ),
        &[],
    );
    assert_eq!(
        found.by,
        "The geometric intents of `M5+M7+M8` (minimal without same well)"
    );
    assert_eq!(found.rating.as_known(), Some(Rating::OK));
}

/// table_test.py's "a waiver of the keep-off is named with its reason":
/// each drawing's waiver covers its own drawing's conductors alone, named
/// with their share; another drawing's, which no waiver covers, so.
#[test]
fn a_waiver_of_the_keep_off_is_named_with_its_reason() {
    let mut found = report(
        "gf180mcuD",
        vec![Group {
            name: "M1+M2".into(),
            level: "precise".into(),
            meets: "precise".into(),
            rules: vec![rule("no_unrelated_conductors", true)],
            waivers: vec![Waiver {
                why: "the straps stand over the axis".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    assert!(line_of(&found, &[]).result.contains(
        "Allows unrelated conductors over or under `M1+M2`: the straps stand over the axis"
    ));
    let group = &mut found.groups[0];
    group.waivers.push(Waiver {
        drawing: "first".into(),
        why: "its columns".into(),
        ..Default::default()
    });
    group.rules[0].crossings = [("", 0.6), ("X3", 0.1), ("first", 0.25)]
        .iter()
        .map(|(drawing, percent)| Crossing {
            drawing: (*drawing).into(),
            percent: *percent,
            ..Default::default()
        })
        .collect();
    let line = line_of(&found, &[]);
    for words in [
        "Allows unrelated conductors over or under `M1+M2` (0.6 % of a member's area): the \
         straps stand over the axis",
        "Allows unrelated conductors over or under `M1+M2` in `first`'s own drawing (0.25 % of a \
         member's area): its columns",
        "Unrelated conductors over or under `M1+M2` in `X3`'s own drawing (0.1 % of a member's \
         area), which no waiver covers",
    ] {
        assert!(line.result.contains(words), "{words}");
    }
    assert!(problems_of_line(&line).is_empty());
}

/// table_test.py's "a parent's waiver of a placed block's group is its
/// own".
#[test]
fn a_parents_waiver_of_a_placed_blocks_group_is_its_own() {
    let crossing = |drawing: &str, percent: f64| Crossing {
        drawing: drawing.into(),
        percent,
        ..Default::default()
    };
    let mut found = report(
        "gf180mcuD",
        vec![Group {
            name: "X1/M1+M2".into(),
            level: "precise".into(),
            meets: "precise".into(),
            rules: vec![Rule {
                crossings: vec![
                    crossing("", 0.4),
                    crossing("X1", 0.2),
                    crossing("core", 0.3),
                ],
                ..rule("no_unrelated_conductors", true)
            }],
            waivers: vec![
                Waiver {
                    why: "the parent's column crosses the pair".into(),
                    ..Default::default()
                },
                Waiver {
                    drawing: "core".into(),
                    why: "core's column".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    );
    found.cell = "parent".into();
    let line = line_of(&found, &[]);
    for words in [
        "Allows unrelated conductors over or under `X1/M1+M2` in the cell's own drawing (0.4 % of \
         a member's area): the parent's column crosses the pair",
        "Allows unrelated conductors over or under `X1/M1+M2` in `core`'s own drawing (0.3 % of a \
         member's area): core's column",
        "Unrelated conductors over or under `X1/M1+M2` in `X1`'s own drawing (0.2 % of a member's \
         area), which no waiver covers",
    ] {
        assert!(line.result.contains(words), "{words}");
    }
    assert!(problems_of_line(&line).is_empty());
}

/// table_test.py's "a same well shortfall goes to its PDK's line": the
/// same well is a guideline of gf180mcuD's, MP.13, so its shortfall fails
/// the Matching guidance line, Not followed, and the Matching line stays
/// OK; sky130A has no MP.13, and the rule holds by intent on its Matching
/// line.
#[test]
fn a_same_well_shortfall_goes_to_its_pdks_line() {
    for (pdk, answers, failing, rating, passing) in [
        (
            "gf180mcuD",
            gf180mcud(),
            "Matching guidance",
            Rating::NOT_FOLLOWED,
            Some("Matching"),
        ),
        ("sky130A", sky130a(), "Matching", Rating::NOT_OK, None),
    ] {
        let found = report(
            pdk,
            vec![Group {
                name: "R1+R2".into(),
                level: "minimal".into(),
                rules: vec![rule("unit_devices", true), rule("same_well", false)],
                ..Default::default()
            }],
        );
        let lines = lines_of(&found, &answers);
        assert_eq!(lines[failing].rating.as_known(), Some(rating), "{pdk}");
        assert!(
            lines[failing]
                .result
                .contains("R1+R2: same_well falls short"),
            "{pdk}"
        );
        if let Some(passing) = passing {
            assert_eq!(lines[passing].rating.as_known(), Some(Rating::OK));
            assert!(!lines[passing].result.contains("same_well"));
            assert_eq!(lines[failing].basis.as_known(), Some(Basis::GUIDELINE));
        }
    }
}

/// table_test.py's "a failing rule keeps its drawings' shares".
#[test]
fn a_failing_rule_keeps_its_drawings_shares() {
    let found = report(
        "gf180mcuD",
        vec![Group {
            name: "M1+M2".into(),
            level: "precise".into(),
            rules: vec![Rule {
                value: 60.5,
                limit: 1.0,
                unit: "%".into(),
                crossings: vec![
                    Crossing {
                        percent: 60.0,
                        ..Default::default()
                    },
                    Crossing {
                        drawing: "first".into(),
                        percent: 0.5,
                        ..Default::default()
                    },
                ],
                ..rule("no_unrelated_conductors", false)
            }],
            waivers: vec![Waiver {
                drawing: "first".into(),
                why: "its columns".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    let line = line_of(&found, &[]);
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(line.result.starts_with("Fails: "), "{}", line.result);
    for words in [
        "Allows unrelated conductors over or under `M1+M2` in `first`'s own drawing (0.5 % of a \
         member's area): its columns",
        "Unrelated conductors over or under `M1+M2` in the cell's own drawing (60 % of a member's \
         area), which no waiver covers",
    ] {
        assert!(line.result.contains(words), "{words}");
    }
}

/// table_test.py's "a waiver is named on its rule's line alone":
/// gf180mcuD's matching guidelines have a line of their own, and a waiver
/// of the keep-off goes with no unrelated conductors, the rule that it
/// waives, on the Matching line.
#[test]
fn a_waiver_is_named_on_its_rules_line_alone() {
    let found = report(
        "gf180mcuD",
        vec![Group {
            name: "M1+M2".into(),
            level: "precise".into(),
            rules: vec![
                Rule {
                    crossings: vec![Crossing {
                        percent: 0.6,
                        ..Default::default()
                    }],
                    ..rule("no_unrelated_conductors", true)
                },
                rule("same_well", true),
            ],
            waivers: vec![Waiver {
                why: "its straps".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
    );
    let lines = lines_of(&found, &gf180mcud());
    assert!(lines["Matching"].result.contains(
        "Allows unrelated conductors over or under `M1+M2` (0.6 % of a member's area): its straps"
    ));
    assert!(
        !lines["Matching guidance"]
            .result
            .contains("Allows unrelated conductors")
    );
}

/// table_test.py's "the non-minimum size names its source and a
/// guideline": gf180mcuD's matching line names the source of the multiple,
/// and that it states it as a guideline; an answer that isn't one says no
/// such thing; and where no group is checked, the rules hold nothing.
#[test]
fn the_non_minimum_size_names_its_source_and_a_guideline() {
    let mut answers = gf180mcud();
    let line = |answers: &Pdk| line_of(&toy(), &matching_left_out(answers, &[])).result;
    assert!(line(&answers).contains(
        "Non-minimum size holds 2 times each class's least L and W, from GF180MCU design manual, \
         10.6.2 (MP.9), a guideline"
    ));
    answers.matching.sizes.get_or_insert_default().guideline = false;
    assert!(line(&answers).contains("10.6.2 (MP.9)"));
    assert!(!line(&answers).contains("(MP.9), a guideline"));
    let empty = line_of(
        &report("gf180mcuD", Vec::new()),
        &matching_left_out(&answers, &[]),
    );
    assert_eq!(empty.result, "No matched group");
}

/// table_test.py's "a placed block's shortfall is an issue": where every
/// group is unchecked, but a block that it places falls short in its cell,
/// as that block's own test checks.
#[test]
fn a_placed_blocks_shortfall_is_an_issue() {
    let mut found = toy();
    found.groups[0].unchecked = "its members are instances".into();
    found.groups[0].rules.clear();
    found.groups.push(Group {
        name: "X1/M1+M2".into(),
        members: members_named("X1/M1+M2"),
        level: "precise".into(),
        unchecked: "its members are instances".into(),
        rules: vec![Rule {
            inner: true,
            ..rule("end_dummies", false)
        }],
        ..Default::default()
    });
    let lines = lines_of(&found, &sky130a());
    let matching = &lines["Matching"];
    assert_eq!(matching.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        matching
            .result
            .contains("`X1/M1+M2` (end dummies) falls short as in X1's cell by itself"),
        "{}",
        matching.result
    );
}

/// table_test.py's "what the block lists with why and its bound", its
/// Matching line: the rule that the block lists, accepted with its
/// reason, Not OK, but no mark of the block unfinished.
#[test]
fn what_the_block_lists_with_why_and_its_bound() {
    let mut found = toy();
    found.groups[0].rules[0].passed = false;
    let lines: HashMap<String, Line> = matching_lines(
        &found,
        &sky130a(),
        &listed(&["matching|M1+M2: end_dummies||no room"]),
        &block(),
    )
    .unwrap()
    .into_iter()
    .map(|line| (line.check.clone(), line))
    .collect();
    assert_eq!(
        lines["Matching"].result,
        format!(
            "Every other rule met. Accepts `M1+M2: end_dummies`: no room. `X1+X2` not checked: its \
             members are instances. {SIZES_WORDS}"
        )
    );
    assert_eq!(lines["Matching"].rating.as_known(), Some(Rating::NOT_OK));
}

/// An estimate that held a group, as `_estimated_reports` gives sky130A's
/// matched sizes: held as Ledare's, the line rests on it; declined, the
/// line is Unchecked and says why, resting on nothing; overridden, the
/// block's figure holds the rule, and the line says so. Not one of
/// table_test.py's cases: its EstimatesTest reads the whole table.
#[test]
fn an_estimate_of_the_sizes_held_declined_or_overridden() {
    let figure = EstimatedFigure {
        estimate: "estimated_matched_sizes".into(),
        field: "sizes".into(),
        firmness: "Ledare's rough estimate".into(),
        basis: "another PDK's rule".into(),
        source: "GF180MCU's MP.9".into(),
        missing: "SkyWater publishes none".into(),
        held: 1,
        ..Default::default()
    };
    let mut found = toy();
    found.groups[0].rules.push(Rule {
        value: 3.33,
        limit: 2.0,
        estimate: figure.estimate.clone(),
        ..rule("non_minimum_size", true)
    });
    found.estimated.push(figure.clone());
    let mut answers = sky130a();
    let sizes = answers.matching.sizes.get_or_insert_default();
    sizes.answer = Some(matched_sizes::Answer::LeastMultiple(2.0));
    sizes.guideline = true;
    let block = Block {
        estimates: vec![Estimate {
            name: figure.estimate.clone(),
            pdks: vec!["sky130A".into()],
            answers: "matching".into(),
            unit: String::new(),
        }],
        readers: vec![("matching".into(), vec!["matching".into()])],
        ..Block::default()
    };
    let lines_with = |taken: Taken| -> HashMap<String, Line> {
        let listed = Listed {
            taken,
            ..listed(&[])
        };
        matching_lines(&found, &answers, &listed, &block)
            .unwrap()
            .into_iter()
            .map(|line| (line.check.clone(), line))
            .collect()
    };
    let held = lines_with(Taken::default());
    let size = &held["Matched pair size"];
    assert_eq!(
        size.resting,
        "non-minimum size against the PDK package's rough estimate"
    );
    assert_eq!(size.basis.as_known(), Some(Basis::GUIDELINE));
    assert_eq!(
        size.result,
        "Every rule met. `X1+X2` not checked: its members are instances. Non-minimum size holds 2 \
         times each class's least L and W, by the PDK package's rough estimate, from another \
         PDK's rule, GF180MCU's MP.9, as SkyWater publishes none. \
         Intent scope: devices in matched groups; other devices are outside this guideline check"
    );
    assert_eq!(
        size.by,
        "The matched groups' intents; for matching variation"
    );
    assert_eq!(problems_of_line(size), Vec::<String>::new());
    let mut empty_citation = size.clone();
    empty_citation.by = "The matched groups' intents; ; for matching variation".to_string();
    assert_eq!(
        problems_of_line(&empty_citation),
        vec!["what checked it isn't its sources'".to_string()]
    );
    assert_eq!(held["Matching"].resting, "");

    let mut declined = Taken::default();
    declined
        .declined
        .set(&figure.estimate, "too rough".to_string());
    let size = &lines_with(declined)["Matched pair size"];
    assert_eq!(size.rating.as_known(), Some(Rating::UNCHECKED));
    assert_eq!(size.resting, "");
    assert!(
        size.result.contains(
            "Non-minimum size isn't checked: The PDK package's rough estimate declined, as its \
             exceptions file lists: too rough"
        ),
        "{}",
        size.result
    );

    let mut overridden = Taken::default();
    overridden
        .overridden
        .set(&figure.estimate, "measured".to_string());
    let mut own = Dict::new();
    own.set("", 4.0);
    overridden.figures.set(&figure.estimate, own);
    let size = &lines_with(overridden)["Matched pair size"];
    assert_eq!(size.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    // The block's figure, 4, is more than the group's 3.33, which the
    // block doesn't list.
    assert_eq!(
        size.result,
        "Fails: M1+M2: non_minimum_size falls short, which guideline_declines doesn't list for \
         matching on sky130A. Intent scope: devices in matched groups; other devices are outside \
         this guideline check"
    );
    assert_eq!(
        size.resting,
        "non-minimum size against the block's own figure, in place of the PDK package's estimate"
    );
}

/// sky130A's toy report with Ledare's estimate of the sizes holding a
/// group, as `_estimated_reports` gives it, the answers that it fills and
/// the block whose reader reads it.
fn sized() -> (MatchingReport, Pdk, Block) {
    let figure = EstimatedFigure {
        estimate: "estimated_matched_sizes".into(),
        field: "sizes".into(),
        firmness: "Ledare's rough estimate".into(),
        basis: "another PDK's rule".into(),
        source: "GF180MCU's MP.9".into(),
        missing: "SkyWater publishes none".into(),
        held: 1,
        ..Default::default()
    };
    let mut found = toy();
    found.groups[0].rules.push(Rule {
        value: 3.33,
        limit: 2.0,
        estimate: figure.estimate.clone(),
        ..rule("non_minimum_size", true)
    });
    found.estimated.push(figure.clone());
    let mut answers = sky130a();
    let sizes = answers.matching.sizes.get_or_insert_default();
    sizes.answer = Some(matched_sizes::Answer::LeastMultiple(2.0));
    sizes.guideline = true;
    let block = Block {
        estimates: vec![Estimate {
            name: figure.estimate.clone(),
            pdks: vec!["sky130A".into()],
            answers: "matching".into(),
            unit: String::new(),
        }],
        readers: vec![("matching".into(), vec!["matching".into()])],
        ..Block::default()
    };
    (found, answers, block)
}

/// The lines of `report` on `answers`, by check, as `listed` lists and
/// `taken` takes.
fn taken_lines(
    report: &MatchingReport,
    answers: &Pdk,
    block: &Block,
    known: &[&str],
    taken: Taken,
) -> Result<HashMap<String, Line>, String> {
    let listed = Listed {
        taken,
        ..listed(known)
    };
    Ok(matching_lines(report, answers, &listed, block)?
        .into_iter()
        .map(|line| (line.check.clone(), line))
        .collect())
}

/// A table of one process of `lines`, as the crate's table holds them,
/// for the gate's whole consistency check.
fn table_of(lines: &[Line]) -> signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
    let slots: Vec<crate::lines::Slot> = lines
        .iter()
        .cloned()
        .map(crate::lines::Slot::line)
        .collect();
    let processes = vec![crate::table::process_table("sky130A", &slots)];
    let introduction = crate::render::introduction(&processes);
    signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
        target: "//probe".into(),
        block: "//probe".into(),
        processes,
        introduction,
        ..Default::default()
    }
}

/// The items of a known report as the line composes them: a figure that
/// is a least, the non-minimum size, its ratio the figure's to the value,
/// infinite of a value of 0; a figure that is a most, the value's to it; a
/// rule of no figure, a limit of 0, not held; a rule that the block lists,
/// its entry's why and bound, by its members in another order; its test's
/// verdict, `over`; and a crossing, a share of one drawing.
#[test]
fn composed_items_from_a_known_report() {
    let found = report(
        "sky130A",
        vec![
            Group {
                name: "M1+M2".into(),
                level: "precise".into(),
                rules: vec![
                    Rule {
                        value: 3.0,
                        limit: 2.0,
                        ..rule("non_minimum_size", true)
                    },
                    Rule {
                        value: 60.5,
                        limit: 1.0,
                        unit: "%".into(),
                        crossings: vec![Crossing {
                            drawing: "first".into(),
                            percent: 60.0,
                            ..Default::default()
                        }],
                        ..rule("no_unrelated_conductors", false)
                    },
                    Rule {
                        value: 0.1,
                        unit: "um".into(),
                        ..rule("unit_devices", true)
                    },
                ],
                ..Default::default()
            },
            Group {
                name: "M3+M4".into(),
                level: "moderate".into(),
                rules: vec![Rule {
                    value: 0.0,
                    limit: 2.0,
                    ..rule("non_minimum_size", false)
                }],
                ..Default::default()
            },
        ],
    );
    let lines = matching_lines(
        &found,
        &sky130a(),
        &listed(&[
            "matching|M2+M1: no_unrelated_conductors|1.5|no room",
            "matching|M4+M3: non_minimum_size||thin",
        ]),
        &block(),
    )
    .unwrap();
    let line = &lines[0];
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    let item = |name: &str, at: usize| -> &Item {
        line.items
            .iter()
            .filter(|item| item.item == name && item.quantity != CROSSING)
            .nth(at)
            .unwrap_or_else(|| panic!("{name}"))
    };
    let size = item("M1+M2: non_minimum_size", 0);
    assert_eq!(
        (size.held, size.least, size.ratio, size.over),
        (true, true, 2.0 / 3.0, false)
    );
    assert_eq!((size.accepted.as_str(), size.at_most), ("", None));
    let none = item("M3+M4: non_minimum_size", 0);
    assert_eq!(
        (
            none.held,
            none.ratio,
            none.over,
            none.accepted.as_str(),
            none.at_most
        ),
        (true, f64::INFINITY, true, "thin", None)
    );
    let crossed = item("M1+M2: no_unrelated_conductors", 0);
    assert_eq!(
        (crossed.held, crossed.least, crossed.ratio, crossed.over),
        (true, false, 60.5, true)
    );
    assert_eq!(
        (crossed.accepted.as_str(), crossed.at_most),
        ("no room", Some(1.5))
    );
    // Accepted by the entry that names it, as the block lists it, its group's
    // members in the block's order.
    assert_eq!(
        (
            crossed.role.as_str(),
            crossed.accepted_by.as_str(),
            crossed.accepted_as.as_str()
        ),
        (RULE, KNOWN_VIOLATION, "M2+M1: no_unrelated_conductors")
    );
    let unit = item("M1+M2: unit_devices", 0);
    assert_eq!((unit.held, unit.ratio, unit.over), (false, 0.0, false));
    let crossing = line
        .items
        .iter()
        .find(|item| item.role == CROSSING)
        .unwrap();
    assert_eq!(
        (
            crossing.value,
            crossing.unit.as_str(),
            crossing.quantity.as_str(),
            crossing.places[0].drawing.as_str(),
            crossing.places[0].devices.clone()
        ),
        (
            60.0,
            "%",
            "no_unrelated_conductors",
            "first",
            vec!["M1".to_string(), "M2".to_string()]
        )
    );
    assert!(
        line.result
            .contains("Accepts `M2+M1: no_unrelated_conductors` (at most 1.5): no room"),
        "{}",
        line.result
    );
    assert_eq!(problems_of_line(line), Vec::<String>::new());
    assert_eq!(
        crate::gate::consistent(&table_of(&lines)),
        Vec::<String>::new()
    );
}

/// A decline or an override of an estimate that held nothing, the test's
/// failure in listing's words; an override without the block's figure,
/// refused as `_given`'s KeyError; and where both an entry that names no
/// group and rule and that override are, the entry's refusal, as
/// `rules_of` reads the entries before `_given` reads the figure.
#[test]
fn a_stale_override_an_override_without_a_figure_and_the_refusals_order() {
    let (mut found, answers, block) = sized();
    let name = "estimated_matched_sizes";
    let mut stale = Taken::default();
    stale.overridden.set(name, "measured".to_string());
    let mut own = Dict::new();
    own.set("", 3.0);
    stale.figures.set(name, own.clone());
    found.estimated[0].held = 0;
    let lines = taken_lines(&found, &answers, &block, &[], stale).unwrap();
    assert!(
        lines["Matched pair size"].result.starts_with(
            "Fails: the target overrides estimated_matched_sizes on sky130A, but the matching \
             check held nothing in the block to it: remove it"
        ),
        "{}",
        lines["Matched pair size"].result
    );
    found.estimated.clear();
    let mut stale = Taken::default();
    stale.declined.set(name, "too rough".to_string());
    let lines = taken_lines(&found, &answers, &block, &[], stale).unwrap();
    assert!(lines["Matched pair size"].result.starts_with(
        "Fails: the target declines estimated_matched_sizes on sky130A, which the matching \
         check didn't hold: remove it"
    ));

    let (found, answers, block) = sized();
    let mut unfigured = Taken::default();
    unfigured.overridden.set(name, "measured".to_string());
    assert_eq!(
        taken_lines(&found, &answers, &block, &[], unfigured.clone()).err(),
        Some("'estimated_matched_sizes'".to_string())
    );
    assert_eq!(
        taken_lines(
            &found,
            &answers,
            &block,
            &["matching|M1 non-minimum size||w"],
            unfigured
        )
        .err(),
        Some(
            "matching lists M1 non-minimum size, which isn't a matched group and a rule"
                .to_string()
        )
    );
}

/// The gate's check of a matching line's structure against its words and
/// its other structure: each mutation that leaves the words is found.
#[test]
fn the_structure_that_the_words_decide_is_checked() {
    let (mut found, mut answers, block) = sized();
    answers.matching.sizes.get_or_insert_default().source = "a source of a test's".into();
    found.groups[0].rules.push(Rule {
        value: 0.6,
        limit: 1.0,
        unit: "%".into(),
        crossings: vec![Crossing {
            drawing: "first".into(),
            percent: 0.6,
            ..Default::default()
        }],
        ..rule("no_unrelated_conductors", true)
    });
    found.groups[0].rules.push(Rule {
        value: 3.0,
        limit: 2.0,
        unit: "%".into(),
        ..rule("equal_metal_coverage", false)
    });
    found.groups[0].waivers.push(Waiver {
        drawing: "first".into(),
        why: "its straps".into(),
        ..Default::default()
    });
    let mut over = Taken::default();
    over.overridden
        .set("estimated_matched_sizes", "measured".to_string());
    let mut own = Dict::new();
    own.set("", 3.0);
    over.figures.set("estimated_matched_sizes", own);
    let lines = taken_lines(
        &found,
        &answers,
        &block,
        &["matching|M2+M1: equal_metal_coverage|1.5|no room"],
        over,
    )
    .unwrap();
    let rule_line = lines["Matching"].clone();
    let size_line = lines["Matched pair size"].clone();
    for line in [&rule_line, &size_line] {
        assert_eq!(
            problems_of_line(line),
            Vec::<String>::new(),
            "{}",
            line.check
        );
    }
    assert!(
        rule_line
            .result
            .contains("Accepts `M2+M1: equal_metal_coverage` (at most 1.5): no room"),
        "{}",
        rule_line.result
    );
    assert!(
        size_line
            .result
            .contains("Its exceptions file gives 3 times the least in place of"),
        "{}",
        size_line.result
    );

    type Mutation = (&'static str, fn(&mut Line));
    /// The first item of a rule's `quantity`, or of a kind, `CROSSING`.
    fn item(line: &mut Line, quantity: &str) -> usize {
        line.items
            .iter()
            .position(|item| {
                item.role == RULE && item.quantity == quantity || item.role == quantity
            })
            .expect(quantity)
    }
    fn acceptance<'a>(line: &'a mut Line, statement: &str) -> &'a mut Acceptance {
        line.sentences
            .iter_mut()
            .find_map(|s| match &mut s.of {
                Some(Of::Acceptance(a)) if a.statement == statement => Some(a),
                _ => None,
            })
            .expect(statement)
    }
    fn left_out(line: &mut Line) -> &mut LeftOut {
        line.sentences
            .iter_mut()
            .find_map(|s| match &mut s.of {
                Some(Of::LeftOut(l)) => Some(l),
                _ => None,
            })
            .expect("a left out")
    }
    let rules: [Mutation; 22] = [
        ("an item's name", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].item = "wrong".into()
        }),
        ("an item's quantity", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].quantity = "compact_placement".into()
        }),
        ("an item's held", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].held = false
        }),
        ("an item's value", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].value = 9.0
        }),
        ("an item's limit", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].limit = 9.0
        }),
        ("an item's ratio", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].ratio = 9.0
        }),
        ("an item's least", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].least = true
        }),
        ("an item's acceptance", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].accepted = "fake".into()
        }),
        ("an item's bound", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].at_most = Some(9.0)
        }),
        ("an item's state", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].state = "midway".into()
        }),
        ("an unaccepted item's acceptance", |l| {
            let at = item(l, "end_dummies");
            l.items[at].accepted = "fake".into()
        }),
        ("an unaccepted item's bound", |l| {
            let at = item(l, "end_dummies");
            l.items[at].at_most = Some(1.0)
        }),
        ("an inapplicable reason", |l| {
            let at = item(l, "equal_metal_coverage");
            l.items[at].unchecked = "fake".into()
        }),
        ("a crossing's held", |l| {
            let at = item(l, CROSSING);
            l.items[at].held = true
        }),
        ("a crossing's place in a cell", |l| {
            let at = item(l, CROSSING);
            l.items[at].places[0].cell = "first".into()
        }),
        ("a group not checked", |l| {
            let at = l.items.iter().position(|i| i.quantity.is_empty()).unwrap();
            l.items[at].unchecked.clear()
        }),
        ("an acceptance's bound", |l| {
            acceptance(l, KNOWN_VIOLATION).items[0].at_most = Some(9.0)
        }),
        ("an acceptance's why", |l| {
            acceptance(l, KNOWN_VIOLATION).why = "fake".into()
        }),
        ("a waiver's statement", |l| {
            acceptance(l, WAIVER).statement = "fake".into()
        }),
        ("a waiver's count", |l| acceptance(l, WAIVER).count = 9),
        ("a waiver's bound", |l| {
            acceptance(l, WAIVER).items[0].at_most = Some(9.0)
        }),
        ("a waiver's devices", |l| {
            acceptance(l, WAIVER).items[0].devices.push("M1".into())
        }),
    ];
    let more: [Mutation; 12] = [
        ("a waiver's cuts", |l| {
            acceptance(l, WAIVER).items[0].cuts = 2
        }),
        ("a waiver's vias", |l| {
            acceptance(l, WAIVER).items[0].at.push("via1".into())
        }),
        ("a waiver's least", |l| {
            acceptance(l, WAIVER).items[0].least = true
        }),
        ("a waiver's bound in words", |l| {
            acceptance(l, WAIVER).items[0].bound_words = "at most 9".into()
        }),
        ("a left out's what", |l| {
            left_out(l).what = vec!["fake".into()]
        }),
        ("a left out's why", |l| left_out(l).why = "fake".into()),
        ("a left out's whose", |l| {
            left_out(l).whose = Whose::WHOSE_UNSPECIFIED.into()
        }),
        ("a group's name", |l| {
            l.checked_by.get_or_insert_default().groups[0].name = "M7+M8".into()
        }),
        ("a measured", |l| {
            l.checked_by.get_or_insert_default().measured = "fake".into()
        }),
        ("a part", |l| l.part = "fake".into()),
        ("a crossing's unit", |l| {
            let at = item(l, CROSSING);
            l.items[at].unit = "um".into()
        }),
        ("a source on the Matching line", |l| {
            l.checked_by.get_or_insert_default().sources.push(Source {
                words: "fake".into(),
                ..Source::default()
            })
        }),
    ];
    for (what, mutate) in rules.iter().chain(&more) {
        let mut line = rule_line.clone();
        mutate(&mut line);
        assert_ne!(problems_of_line(&line), Vec::<String>::new(), "{what}");
    }
    let guidance: [Mutation; 10] = [
        ("its sources", |l| {
            l.checked_by.get_or_insert_default().sources.clear()
        }),
        ("a source's guideline", |l| {
            l.checked_by.get_or_insert_default().sources[0].guideline = false
        }),
        ("its purposes", |l| {
            l.checked_by.get_or_insert_default().purposes.clear()
        }),
        ("an estimate's holds", |l| {
            l.checked_by.get_or_insert_default().estimates[0].holds = "fake".into()
        }),
        ("an estimate's unit", |l| {
            l.checked_by.get_or_insert_default().estimates[0].unit = "%".into()
        }),
        ("an estimate's figure", |l| {
            l.checked_by.get_or_insert_default().estimates[0].ledares[0].value = 9.0
        }),
        ("an estimate's own figure", |l| {
            l.checked_by.get_or_insert_default().estimates[0].blocks[0].value = 9.0
        }),
        ("an estimate's why", |l| {
            l.checked_by.get_or_insert_default().estimates[0].why = "fake".into()
        }),
        ("an estimate's taking", |l| {
            l.checked_by.get_or_insert_default().estimates[0].taken =
                held_estimate::Taken::AS_LEDARES.into()
        }),
        ("an estimate's shortfall", |l| {
            l.checked_by.get_or_insert_default().estimates[0].short = true
        }),
    ];
    for (what, mutate) in &guidance {
        let mut line = size_line.clone();
        mutate(&mut line);
        assert_ne!(problems_of_line(&line), Vec::<String>::new(), "{what}");
    }
}

/// The review's case of a report whose group isn't named in its members'
/// natural order, "M2+M1", as no report of the check's is (matching.py
/// names each group by `group_name`): the test matches a listed group,
/// normalized, with the report's group as the report names it
/// (`matching_reading::mark_known`), so neither the listing's "M1+M2" nor
/// its "M2+M1" accepts the rule, and the line fails, as table.py's does,
/// its item accepted by nothing and of no bound.
#[test]
fn a_group_named_out_of_its_members_order_is_matched_as_the_test_matches_it() {
    let found = report(
        "sky130A",
        vec![Group {
            name: "M2+M1".into(),
            level: "precise".into(),
            rules: vec![Rule {
                value: 1.0,
                limit: 2.0,
                ..rule("end_dummies", false)
            }],
            ..Default::default()
        }],
    );
    for listing in [
        "matching|M1+M2: end_dummies|2|allowed",
        "matching|M2+M1: end_dummies|2|allowed",
    ] {
        let lines = matching_lines(&found, &sky130a(), &listed(&[listing]), &block()).unwrap();
        let line = &lines[0];
        assert_eq!(
            line.result,
            "Fails: M2+M1: end_dummies falls short, which known_violations doesn't list for \
             matching on sky130A; known_violations lists M1+M2: end_dummies for matching, but \
             M1+M2 is no matched group of toy",
            "{listing}"
        );
        let item = &line.items[0];
        assert_eq!((item.accepted.as_str(), item.at_most), ("", None));
        assert_eq!(problems_of_line(line), Vec::<String>::new());
    }
}

/// The non-minimum size is held by a figure whatever its limit: the
/// block's own figure in place of Ledare's estimate may be 0, which
/// nothing refuses, and the rule's ratio is then to 0, as a least's.
#[test]
fn the_sizes_are_held_by_a_figure_of_0() {
    let (found, answers, block) = sized();
    let mut zero = Taken::default();
    zero.overridden
        .set("estimated_matched_sizes", "measured".to_string());
    let mut own = Dict::new();
    own.set("", 0.0);
    zero.figures.set("estimated_matched_sizes", own);
    let lines = taken_lines(&found, &answers, &block, &[], zero).unwrap();
    let line = &lines["Matched pair size"];
    let size = line
        .items
        .iter()
        .find(|item| item.quantity == "non_minimum_size")
        .unwrap();
    assert_eq!(
        (size.held, size.limit, size.ratio, size.over),
        (true, 0.0, 0.0, false)
    );
    assert_eq!(problems_of_line(line), Vec::<String>::new());
}

/// The items' contract of a matching line, from a known report: a group
/// that isn't checked, a rule and a drawing's crossing each by its role; a
/// crossing accepted by its drawing's waiver of the group's keep-off, which
/// names it by the group (`accepted_as`), and one that no waiver covers
/// accepted by nothing; every item placed by its group's members, a
/// crossing by its drawing too, "" the cell's own; and the multiple that the non-minimum size holds a note, not
/// something left out. Each mutation of the structure, the words left
/// alone, is refused.
#[test]
fn the_items_contract() {
    let mut found = report(
        "gf180mcuD",
        vec![
            Group {
                name: "M1+M2".into(),
                level: "precise".into(),
                rules: vec![rule("no_unrelated_conductors", true)],
                waivers: vec![
                    Waiver {
                        why: "the straps".into(),
                        ..Default::default()
                    },
                    Waiver {
                        drawing: "first".into(),
                        why: "its columns".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            Group {
                name: "X1+X2".into(),
                level: "moderate".into(),
                unchecked: "its members are instances".into(),
                ..Default::default()
            },
        ],
    );
    found.groups[0].rules[0].crossings = [("", 0.6), ("X3", 0.1), ("first", 0.25)]
        .iter()
        .map(|(drawing, percent)| Crossing {
            drawing: (*drawing).into(),
            percent: *percent,
            ..Default::default()
        })
        .collect();
    let line = line_of(&found, &matching_left_out(&gf180mcud(), &[]));
    type Shown<'l> = (&'l str, &'l str, &'l str, &'l str, Vec<Place>);
    let shown: Vec<Shown> = line
        .items
        .iter()
        .map(|i| {
            (
                i.role.as_str(),
                i.accepted_by.as_str(),
                i.accepted_as.as_str(),
                i.accepted.as_str(),
                i.places.clone(),
            )
        })
        .collect();
    let placed = |devices: &[&str], drawing: &str| {
        vec![Place {
            devices: devices.iter().map(|d| d.to_string()).collect(),
            drawing: drawing.into(),
            ..Place::default()
        }]
    };
    let pair = ["M1", "M2"];
    assert_eq!(
        shown,
        [
            (RULE, "", "", "", placed(&pair, "")),
            (CROSSING, WAIVER, "M1+M2", "the straps", placed(&pair, "")),
            (CROSSING, "", "", "", placed(&pair, "X3")),
            (
                CROSSING,
                WAIVER,
                "M1+M2",
                "its columns",
                placed(&pair, "first")
            ),
            (GROUP, "", "", "", placed(&["X1", "X2"], "")),
        ]
    );
    assert!(line.items.iter().all(|i| !i.over));
    assert!(
        line.items[1..4]
            .iter()
            .all(|i| i.quantity == "no_unrelated_conductors")
    );
    // What the non-minimum size holds: a note of no one's.
    let size = line
        .sentences
        .iter()
        .find(|s| s.words.starts_with("Non-minimum size holds 2 times"))
        .expect("the size's sentence");
    assert!(matches!(size.of, Some(Of::Note(_))), "{:?}", size.of);
    assert_eq!(problems_of_line(&line), Vec::<String>::new());
    assert_eq!(crate::gate::contract_of(&line), Vec::<String>::new());
    type Change = fn(&mut Line);
    let changes: [(&str, Change); 14] = [
        (
            "a crossing that its waiver of `M1+M2` allows isn't accepted by it",
            |l| l.items[3].accepted_by.clear(),
        ),
        (
            "its item `M1+M2: no_unrelated_conductors` isn't placed by its group's members alone",
            |l| {
                l.items[0].places[0].devices.pop();
            },
        ),
        (
            "its item `M1+M2: no_unrelated_conductors` isn't placed by its group's members alone",
            |l| l.items[0].places[0].devices.push("M3".into()),
        ),
        (
            "its item `M1+M2: no_unrelated_conductors` isn't placed by its group's members alone",
            |l| l.items[0].places[0].devices.reverse(),
        ),
        (
            "its item `M1+M2: no_unrelated_conductors` isn't placed by its group's members alone",
            |l| l.items[0].places[0].nets.push("tail".into()),
        ),
        (
            "its crossing of `M1+M2: no_unrelated_conductors` isn't a share of one drawing",
            |l| l.items[2].places[0].devices.clear(),
        ),
        // A crossing whose place lost its drawing, where a waiver names
        // that drawing: the waiver's acceptance is of no crossing of it.
        (
            "its crossing of `M1+M2: no_unrelated_conductors` is accepted by no waiver of its \
             drawing",
            |l| l.items[3].places[0].drawing.clear(),
        ),
        (
            "its crossing of `M1+M2: no_unrelated_conductors` is accepted by no waiver of its \
             drawing",
            |l| {
                l.items[2].accepted_by = WAIVER.into();
                l.items[2].accepted_as = "M1+M2".into();
                l.items[2].accepted = "its columns".into();
            },
        ),
        (
            "its crossing of `M1+M2: no_unrelated_conductors` isn't a share of one drawing",
            |l| l.items[1].places = vec![Place::default()],
        ),
        (
            "its crossing of `M1+M2: no_unrelated_conductors` isn't a share of one drawing",
            |l| l.items[1].quantity = CROSSING.into(),
        ),
        (
            "its item `X1+X2` isn't a rule of a group that checked it",
            |l| l.items[4].role = RULE.into(),
        ),
        ("its item `X1+X2` isn't a group not checked", |l| {
            l.items[4].places.clear()
        }),
        (
            "its item `M1+M2: no_unrelated_conductors` is of a role, \"\", that no matching item has",
            |l| l.items[0].role.clear(),
        ),
        ("what it leaves out is nobody's", |l| {
            let at = l
                .sentences
                .iter()
                .position(|s| s.words.starts_with("Non-minimum size holds"))
                .expect("the size");
            let words = l.sentences[at].words.clone();
            l.sentences[at] = crate::words::sentence(
                words,
                LeftOut {
                    what: vec![SIZES.into()],
                    why: "holds 2 times each class's least L and W".into(),
                    whose: Whose::LEDARE.into(),
                    ..LeftOut::default()
                },
            );
        }),
    ];
    for (problem, change) in changes {
        let mut changed = line.clone();
        change(&mut changed);
        assert_eq!(changed.result, line.result);
        let found = problems_of_line(&changed);
        assert!(found.iter().any(|p| p == problem), "{problem}: {found:?}");
    }
}

/// Every rule of the items' contract that a matching line meets, on edge
/// inputs (the re-check of C1's fixes): a group named twice, a group whose
/// name begins another's, waivers of one drawing twice and of the cell's
/// own, crossings of one drawing twice, a rule's value and figure NaN, -0
/// or an infinity, entries of the rules at bounds of NaN, -0, 0 and
/// infinity, listed in and out of their members' order, of an empty
/// reason. Each composed line passes the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    let bounded = std::cell::Cell::new(0);
    let mut passing = 0;
    for special in [f64::NAN, -0.0, 0.0, f64::INFINITY] {
        let crossing = |drawing: &str| Crossing {
            drawing: drawing.into(),
            percent: special,
            ..Default::default()
        };
        let group = |name: &str| Group {
            name: name.into(),
            level: "precise".into(),
            rules: vec![
                Rule {
                    value: special,
                    limit: special,
                    ..rule("end_dummies", false)
                },
                Rule {
                    crossings: vec![crossing(""), crossing("first"), crossing("first")],
                    ..rule("no_unrelated_conductors", true)
                },
            ],
            waivers: vec![
                Waiver {
                    why: "straps".into(),
                    ..Default::default()
                },
                Waiver {
                    drawing: "first".into(),
                    why: "".into(),
                    ..Default::default()
                },
                Waiver {
                    drawing: "first".into(),
                    why: "columns".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        for found in [
            report(
                "gf180mcuD",
                vec![group("M1+M2"), group("M1+M2"), group("M1+M22")],
            ),
            report("gf180mcuD", vec![group("M1+M2"), group("M1+M22")]),
        ] {
            for bound in ["nan", "-0", "0", "inf", "-inf", "1", ""] {
                let known = [
                    format!("matching|M2+M1: end_dummies|{bound}|w"),
                    format!("matching|M1+M22: end_dummies|{bound}|why"),
                ];
                let known: Vec<&str> = known.iter().map(String::as_str).collect();
                let Ok(line) = matching_line(&found, &listed(&known), &block(), &[]) else {
                    continue;
                };
                passing += usize::from(!line.result.starts_with("Fails: "));
                assert_eq!(
                    crate::gate::consistent_line(&line),
                    Vec::<String>::new(),
                    "{special} {bound}: {}",
                    line.result
                );
                bounded.set(bounded.get() + crate::gate::bounds_are_held(&line));
            }
        }
    }
    assert!(passing > 0, "no line that doesn't fail");
    assert!(bounded.get() > 0, "no bound held");
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): groups named so, of X11 and of a path beginning with one, whose rules fall short as in their holders' cells and by the block's entries of such reasons; waivers of drawings named so, of such reasons.
/// Each composed line passes the whole gate.
#[test]
fn the_contract_on_hostile_names() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    let mut passing = 0;
    for name in crate::gate::HOSTILE {
        for why in crate::gate::HOSTILE {
            let group = |group: &str, inner: bool| Group {
                name: group.into(),
                level: "precise".into(),
                rules: vec![
                    Rule {
                        inner,
                        ..rule("end_dummies", false)
                    },
                    Rule {
                        inner,
                        crossings: vec![Crossing {
                            drawing: name.into(),
                            percent: 0.5,
                            ..Default::default()
                        }],
                        ..rule("no_unrelated_conductors", false)
                    },
                ],
                waivers: vec![Waiver {
                    drawing: name.into(),
                    why: why.into(),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let found = report(
                "gf180mcuD",
                vec![
                    group(&format!("X11/{name}"), true),
                    group(&format!("X11/X3/{name}"), true),
                    group(&format!("{name}/M1+M2"), true),
                    group(name, false),
                    group("X1/M1+M2", true),
                ],
            );
            let known = [
                format!("matching|{name}: end_dummies||{why}"),
                format!("matching|{name}: no_unrelated_conductors||{why}"),
            ];
            let known: Vec<&str> = known.iter().map(String::as_str).collect();
            let Ok(line) = matching_line(&found, &listed(&known), &block(), &[]) else {
                continue;
            };
            passing += usize::from(!line.result.starts_with("Fails: "));
            holds(&line, &format!("{name:?} {why:?}"));
        }
    }
    // All but those of an empty name, of a group of the cell's own.
    assert!(passing > 150, "{passing} lines that don't fail");
}

/// The shortfalls as in a placed block's cell by itself are its groups'
/// (`Group.inner`), of which the gate makes the line's notes again with the
/// composer's own words and compares them whole (the third re-check of
/// C1): a group that holds no shortfall, or one of a rule that doesn't fall
/// short, or a line whose test fails it that holds one, is refused.
#[test]
fn the_inner_shortfalls_are_the_groups() {
    let mut found = toy();
    found.groups.truncate(1);
    found.groups[0].rules[0].passed = false;
    found.groups[0].rules[0].inner = true;
    found.groups[0].name = "X1/M1+M2".into();
    found.groups[0].members = members_named("X1/M1+M2");
    let mut other = found.groups[0].clone();
    other.name = "X1/X3/M1+M2".into();
    other.members = members_named("X1/X3/M1+M2");
    found.groups.push(other);
    let line = line_of(&found, &[]);
    let by = line.checked_by.as_option().expect("what checked it");
    assert_eq!(
        by.groups
            .iter()
            .map(|g| (g.name.as_str(), g.inner.clone()))
            .collect::<Vec<_>>(),
        [
            ("X1/M1+M2", vec!["end_dummies".to_string()]),
            ("X1/X3/M1+M2", vec!["end_dummies".to_string()])
        ]
    );
    assert!(
        line.result.contains(
            "`X1/M1+M2` (end dummies) and `X1/X3/M1+M2` (end dummies) fall short as in X1's cell by \
             itself"
        ),
        "{}",
        line.result
    );
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
    type Change = fn(&mut Line);
    let changes: [(&str, Change); 3] = [
        (
            "its notes of shortfalls as in placed blocks' cells aren't its groups'",
            |l| l.checked_by.get_or_insert_default().groups[1].inner.clear(),
        ),
        (
            "its rule `X1/X3/M1+M2: end_dummies` falls short, which its words neither accept nor name",
            |l| l.checked_by.get_or_insert_default().groups[1].inner.clear(),
        ),
        (
            "its group `X1/M1+M2` falls short of `same_well` as in its holder's cell, of no over \
             rule",
            |l| {
                l.checked_by.get_or_insert_default().groups[0]
                    .inner
                    .push("same_well".into())
            },
        ),
    ];
    for (problem, change) in changes {
        let found = crate::gate::consistent_changed(&line, change);
        assert!(
            found.iter().any(|p| p.ends_with(problem)),
            "{problem}: {found:?}"
        );
    }
    let mut fails = found.clone();
    fails.error = "the report's error".into();
    let failing = line_of(&fails, &[]);
    assert!(failing.result.starts_with("Fails: "), "{}", failing.result);
    let groups = &failing
        .checked_by
        .as_option()
        .expect("what checked it")
        .groups;
    assert!(!groups.is_empty() && groups.iter().all(|g| g.inner.is_empty()));
    let found = crate::gate::consistent_changed(&failing, |l| {
        l.checked_by.get_or_insert_default().groups[0]
            .inner
            .push("end_dummies".into())
    });
    assert!(
        found
            .iter()
            .any(|p| p
                .ends_with("its test fails it, but a group falls short as in its holder's cell")),
        "{found:?}"
    );
}

/// What the sizes rest on of an estimate whose firmness ends in each of the
/// characters that Python's `str.strip()` takes as space, U+001C to U+001F
/// among them, which Rust's `trim()` keeps (the gate-words re-check's
/// finding 1): composed as table.py strips it, and through the whole gate,
/// which strips it so too.
#[test]
fn what_the_sizes_rest_on_of_any_space() {
    for space in crate::words::tests::PYTHON_SPACES {
        for at in [
            format!("x{space}"),
            format!("{space}x"),
            format!("x{space}y"),
        ] {
            let (mut found, answers, block) = sized();
            found.estimated[0].firmness = at.clone();
            let lines =
                taken_lines(&found, &answers, &block, &[], Taken::default()).expect("its lines");
            let lines: Vec<Line> = lines.into_values().collect();
            let table = table_of(&lines);
            assert_eq!(
                crate::gate::consistent(&table),
                Vec::<String>::new(),
                "{:?}",
                at
            );
        }
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, the estimate's text, of the sizes' rule, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, estimate_fields, holds_of_every_field};
    type R = MatchingReport;
    let fields: Vec<Field<R>> = estimate_fields(|r: &mut R| &mut r.estimated);
    let (found, answers, block) = sized();
    holds_of_every_field(&found, &fields, |report| {
        Ok(
            taken_lines(report, &answers, &block, &[], Taken::default())?
                .into_values()
                .collect(),
        )
    });
}

/// Every double of the matching report's rules and crossings that the gate reads, each set alone to NaN, -0, 0
/// and both infinities (`gate::SPECIAL`): each line that the composer makes
/// passes the whole gate.
#[test]
fn the_lines_of_every_double() {
    use crate::gate::{Double, holds_of_every_double};
    type R = MatchingReport;
    fn each(r: &mut R, set: impl Fn(&mut Rule)) {
        for g in &mut r.groups {
            for rule in &mut g.rules {
                set(rule);
            }
        }
    }
    let fields: Vec<Double<R>> = vec![
        (
            "a rule's value",
            Box::new(|r: &mut R, v: f64| each(r, |x| x.value = v)),
        ),
        (
            "a rule's limit",
            Box::new(|r: &mut R, v: f64| each(r, |x| x.limit = v)),
        ),
        (
            "a crossing's share",
            Box::new(|r: &mut R, v: f64| {
                each(r, |x| {
                    for c in &mut x.crossings {
                        c.percent = v;
                    }
                })
            }),
        ),
    ];
    let mut base = toy();
    base.groups[0].rules = vec![
        Rule {
            value: 3.0,
            limit: 2.0,
            ..rule("end_dummies", false)
        },
        Rule {
            crossings: vec![Crossing {
                drawing: "first".into(),
                percent: 0.5,
                ..Default::default()
            }],
            ..rule("no_unrelated_conductors", true)
        },
    ];
    for known in [vec![], vec!["matching|M1+M2: end_dummies||w"]] {
        let composed = holds_of_every_double(&base, &fields, |report| {
            Ok(vec![matching_line(report, &listed(&known), &block(), &[])?])
        });
        assert!(composed.iter().all(|(_, n)| *n > 0), "{composed:?}");
    }
    let (found, answers, block) = sized();
    let composed = holds_of_every_double(&found, &fields, |report| {
        Ok(
            taken_lines(report, &answers, &block, &[], Taken::default())?
                .into_values()
                .collect(),
        )
    });
    assert!(composed.iter().all(|(_, n)| *n > 0), "{composed:?}");
}

/// Each item is placed by its group's members as the report names them, in
/// its order, and nothing else: a rule's and a group's not checked by the
/// members alone, a crossing's by its drawing too, "" the cell's own; of a
/// placed block's group of three, each member by the block's path. So the
/// sign-off view lights the group's devices, and a placed block's
/// footprint. A report's group without members is refused.
#[test]
fn each_item_is_placed_by_its_groups_members() {
    let three = ["X1/X3/M2", "X1/X3/M9", "X1/X3/M10"];
    let found = report(
        "gf180mcuD",
        vec![
            Group {
                name: "X1/X3/M2+M9+M10".into(),
                level: "precise".into(),
                members: three.iter().map(|m| m.to_string()).collect(),
                rules: vec![
                    rule("end_dummies", false),
                    Rule {
                        crossings: [("", 0.5), ("X1", 0.25)]
                            .iter()
                            .map(|(drawing, percent)| Crossing {
                                drawing: (*drawing).into(),
                                percent: *percent,
                                ..Default::default()
                            })
                            .collect(),
                        ..rule("no_unrelated_conductors", true)
                    },
                ],
                ..Default::default()
            },
            Group {
                name: "X5+X6".into(),
                level: "moderate".into(),
                unchecked: "its members are instances".into(),
                ..Default::default()
            },
        ],
    );
    let line = line_of(&found, &[]);
    let places = |devices: &[&str], drawing: &str| {
        vec![Place {
            devices: devices.iter().map(|d| d.to_string()).collect(),
            drawing: drawing.into(),
            ..Place::default()
        }]
    };
    let shown: Vec<(&str, Vec<Place>)> = (line.items.iter())
        .map(|i| (i.role.as_str(), i.places.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            (RULE, places(&three, "")),
            (RULE, places(&three, "")),
            (CROSSING, places(&three, "")),
            (CROSSING, places(&three, "X1")),
            (GROUP, places(&["X5", "X6"], "")),
        ]
    );
    assert_eq!(problems_of_line(&line), Vec::<String>::new());
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
    // A group without its members is refused, rather than its items left
    // without a place.
    let mut bare = found.clone();
    bare.groups[1].members.clear();
    assert_eq!(
        matching_line(&bare, &listed(&[]), &block(), &[]).err(),
        Some("the matching report's group `X5+X6` names no members".to_string())
    );
}

/// The items of the matched pairs' sizes, on gf180mcuD's line of its
/// guidelines, are the same groups' items, placed alike.
#[test]
fn the_sizes_items_are_placed_alike() {
    let found = report(
        "gf180mcuD",
        vec![Group {
            name: "M1+M2".into(),
            level: "precise".into(),
            rules: vec![
                rule("end_dummies", true),
                Rule {
                    value: 1.0,
                    limit: 2.0,
                    ..rule("non_minimum_size", false)
                },
            ],
            ..Default::default()
        }],
    );
    let lines = lines_of(&found, &gf180mcud());
    let pair = vec![Place {
        devices: vec!["M1".into(), "M2".into()],
        ..Place::default()
    }];
    let mut seen = 0;
    for line in lines.values() {
        for item in &line.items {
            assert_eq!(item.places, pair, "{}: {}", line.check, item.item);
            seen += 1;
        }
        assert_eq!(
            problems_of_line(line),
            Vec::<String>::new(),
            "{}",
            line.check
        );
    }
    assert!(
        lines
            .values()
            .any(|l| l.items.iter().any(|i| i.quantity == "non_minimum_size")),
        "{:?}",
        lines.keys().collect::<Vec<_>>()
    );
    assert_eq!(seen, 2);
}
