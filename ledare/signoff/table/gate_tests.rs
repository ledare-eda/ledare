//! The parity test's comparison, on tables made up for it: table.py's rows
//! of families not ported yet skipped, ported ones compared byte for byte,
//! and each difference, a deliberate one among them, failing it.

use signoff_table_rust_proto::ledare::signoff::table::{Family, Rating, Sentence};

use super::*;
use crate::lines::{Slot, lvs_line, no_spec_line};
use crate::render::INTRO;
use crate::table::process_table;
use crate::words::{UNLISTED, failing, single};
use crate::worst::{Of, Worst, at_worst};

const HEAD: &str =
    "<!-- Rendered by `bazel run //t:t_signoff_table`. -->\n\n# Sign-off of //t:t\n\n";

fn lvs() -> lvs_report_rust_proto::ledare::LvsReport {
    lvs_report_rust_proto::ledare::LvsReport {
        netlists_match: true,
        properties_match: true,
        ..Default::default()
    }
}

const LVS_ROW: &str = "| LVS: OK | Devices, sizes, connections and bodies match | Magic's \
    extraction, compared with the schematic by netgen |";
const SPEC_ROW: &str =
    "| Spec: Unchecked | None: nothing judges the block, so no other block can use it |  |";

/// table.py's markdown of `parts`, each a heading and its rows.
fn markdown(intro: &str, parts: &[(&str, &[&str])]) -> String {
    let mut out = format!("{HEAD}{intro}\n");
    for (heading, rows) in parts {
        out.push_str(&format!(
            "\n{heading}\n\n| Check | Result | What checked it |\n|---|---|---|\n"
        ));
        for row in *rows {
            out.push_str(row);
            out.push('\n');
        }
    }
    out
}

fn slots() -> Vec<(String, Vec<Slot>)> {
    vec![(
        "sky130A".to_string(),
        vec![
            Slot::unported(Family::DRC, "drc", Basis::RULE, vec!["DRC".to_string()]),
            Slot::line(lvs_line(&lvs())),
            Slot::unported(
                Family::VOLTAGES,
                "voltages: supply",
                Basis::RULE,
                vec!["Voltages: supply".to_string()],
            ),
            Slot::unported(
                Family::VOLTAGES,
                "voltages: junctions",
                Basis::RULE,
                vec!["Voltages: junctions".to_string()],
            ),
            Slot::line(no_spec_line()),
            Slot::unported_by(
                Family::PACKAGE_GUIDELINE,
                "package_guidelines",
                Basis::GUIDELINE,
                "The DRC package's guideline deck (",
            ),
        ],
    )]
}

fn python() -> String {
    markdown(
        INTRO,
        &[
            (
                "## sky130A rules: 3 OK, 1 Unchecked",
                &[
                    "| DRC: OK | No violations | KLayout's `x.drc` |",
                    LVS_ROW,
                    "| Voltages: junctions: OK | Worst 0.94 of 1.95 V, `M2: reverse V_DB` | y |",
                    SPEC_ROW,
                ],
            ),
            (
                "## sky130A guidelines: 2 OK",
                &[
                    "| Bus turns: OK | No findings | The DRC package's guideline deck (DMF.1); for \
                     manufacturing yield |",
                    "| Acute corners: OK | No findings | The DRC package's guideline deck (SH.2) |",
                ],
            ),
        ],
    )
}

/// The crate's markdown: the same frame, its ported rows alone.
fn rust() -> String {
    markdown(
        INTRO,
        &[("## sky130A rules: 1 OK, 1 Unchecked", &[LVS_ROW, SPEC_ROW])],
    )
}

#[test]
fn ported_rows_compared_and_the_others_skipped() {
    let found = compare(&python(), &rust(), &slots());
    assert_eq!(found.problems, Vec::<String>::new());
    assert_eq!((found.rows, found.compared, found.skipped), (6, 2, 4));
    assert_eq!((found.headings, found.headings_compared), (2, 0));
}

/// A deliberate difference in a ported row fails it, naming both rows.
#[test]
fn a_deliberate_difference_fails() {
    let changed = python().replace(
        "Devices, sizes, connections",
        "Devices, sizes and connections",
    );
    let found = compare(&changed, &rust(), &slots());
    assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
    assert!(found.problems[0].contains("rows differ"));
    assert!(found.problems[0].contains("Devices, sizes and connections"));
}

/// A ported row that table.py lacks, and one of table.py's that no slot
/// gives, each fail.
#[test]
fn a_row_on_one_side_alone_fails() {
    let without = python().replace(&format!("{LVS_ROW}\n"), "");
    let found = compare(&without, &rust(), &slots());
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("the crate lists `LVS`")),
        "{:?}",
        found.problems
    );
    let extra = python().replace(SPEC_ROW, &format!("| Spurious: OK | x | y |\n{SPEC_ROW}"));
    let found = compare(&extra, &rust(), &slots());
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("no line of the crate's")),
        "{:?}",
        found.problems
    );
}

/// A row of a line that the crate rates Unlisted fails, as the crate would
/// leave out what table.py lists.
#[test]
fn an_unlisted_line_that_table_py_lists_fails() {
    let mut mine = slots();
    mine[0].1[1] = Slot::line(Line {
        rating: UNLISTED.into(),
        ..lvs_line(&lvs())
    });
    let found = compare(&python(), &rust(), &mine);
    assert!(
        found.problems.iter().any(|p| p.contains("rates Unlisted")),
        "{:?}",
        found.problems
    );
}

/// Rows out of the slots' order fail: a ported row before an unported one
/// that table.py has after it.
#[test]
fn rows_in_another_order_fail() {
    let swapped = python().replace(
        &format!("| DRC: OK | No violations | KLayout's `x.drc` |\n{LVS_ROW}"),
        &format!("{LVS_ROW}\n| DRC: OK | No violations | KLayout's `x.drc` |"),
    );
    let found = compare(&swapped, &rust(), &slots());
    assert!(!found.problems.is_empty());
}

/// The first lines, the introduction, one of table.py's four, and the
/// processes in order.
#[test]
fn the_frame() {
    let other = python().replace("//t:t\n", "//t:u\n");
    assert!(compare(&other, &rust(), &slots()).problems[0].contains("first lines"));
    let intro = python().replace(INTRO, &format!("{INTRO} Something else."));
    assert!(compare(&intro, &rust(), &slots()).problems[0].contains("introduction"));
    let estimates = python().replace(INTRO, &format!("{INTRO} {ESTIMATES_INTRO}"));
    assert_eq!(
        compare(&estimates, &rust(), &slots()).problems,
        Vec::<String>::new()
    );
    let pdk = python().replace("## sky130A", "## gf180mcuD");
    assert!(
        compare(&pdk, &rust(), &slots())
            .problems
            .iter()
            .any(|p| p.contains("processes"))
    );
}

/// A row's cells, its escaped pipes kept within them.
#[test]
fn a_rows_cells() {
    assert_eq!(
        cells("| a: OK | b \\| c |  |"),
        Some(["a: OK", "b \\| c", ""])
    );
    assert_eq!(cells("| a | b |"), None);
    assert_eq!(cells("|---|---|---|"), None);
}

/// A row is of a check rated, not of a check whose name another begins
/// with: "Voltages" isn't "Voltages: supply".
#[test]
fn a_row_of_its_check_alone() {
    let voltages = Slot::unported(
        Family::UNANSWERED,
        "voltages",
        Basis::RULE,
        vec!["Voltages".to_string()],
    );
    assert!(!matches(&voltages, "| Voltages: supply: OK | x | y |"));
    assert!(matches(&voltages, "| Voltages: Unsupported | x |  |"));
    assert!(matches(
        &voltages,
        "| Voltages: OK, V_GB against Ledare's rough estimate | x |  |"
    ));
    let matching = Slot::unported(
        Family::MATCHING,
        "matching",
        Basis::RULE,
        vec!["Matching".to_string()],
    );
    assert!(!matches(&matching, "| Matching guidance: OK | x | y |"));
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

/// A part's heading is compared where every slot of the part is ported,
/// and the whole text where every slot of the table is: here the rules',
/// whose heading's counts the crate makes, and not the guidelines', one of
/// whose slots isn't ported.
#[test]
fn a_ported_parts_heading_and_a_ported_tables_text() {
    let mut mine = slots();
    mine[0]
        .1
        .retain(|slot| slot.ported() || slot.basis == Basis::GUIDELINE);
    let rust = render(&table_of(&mine[0].1)).expect("rendered");
    assert!(rust.contains("\n## sky130A rules: 1 OK, 1 Unchecked\n"));
    let python = markdown(
        INTRO,
        &[
            ("## sky130A rules: 1 OK, 1 Unchecked", &[LVS_ROW, SPEC_ROW]),
            (
                "## sky130A guidelines: 1 OK",
                &["| Acute corners: OK | No findings | The DRC package's guideline deck (SH.2) |"],
            ),
        ],
    );
    let found = compare(&python, &rust, &mine);
    assert_eq!(found.problems, Vec::<String>::new());
    assert_eq!((found.headings, found.headings_compared), (2, 1));
    let counted = python.replace("rules: 1 OK, 1 Unchecked", "rules: 2 OK");
    let found = compare(&counted, &rust, &mine);
    assert!(
        found.problems.iter().any(|p| p.contains("headings differ")),
        "{:?}",
        found.problems
    );
    // Every slot ported: the whole text, introduction and all.
    mine[0].1.retain(|slot| slot.ported());
    let rust = render(&table_of(&mine[0].1)).expect("rendered");
    let python = markdown(
        INTRO,
        &[("## sky130A rules: 1 OK, 1 Unchecked", &[LVS_ROW, SPEC_ROW])],
    );
    assert_eq!(rust, python);
    assert_eq!(
        compare(&python, &rust, &mine).problems,
        Vec::<String>::new()
    );
    let estimates = python.replace(INTRO, &format!("{INTRO} {ESTIMATES_INTRO}"));
    assert!(
        compare(&estimates, &rust, &mine)
            .problems
            .iter()
            .any(|p| p.contains("the tables differ"))
    );
}

/// A ported line of a part that table.py lacks fails: a guideline that the
/// crate lists where table.py has no Guidelines part.
#[test]
fn a_ported_line_of_a_part_that_table_py_lacks_fails() {
    let mut guideline = no_spec_line();
    guideline.basis = Basis::GUIDELINE.into();
    let mut mine = slots();
    mine[0].1.push(Slot::line(guideline));
    let python = python();
    let without = &python[..python.find("\n## sky130A guidelines").expect("a part")];
    let found = compare(without, &rust(), &mine);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("the crate lists `Spec`, which table.py doesn't")),
        "{:?}",
        found.problems
    );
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
    wrong.resting = "against Ledare's rough estimate".into();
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
        "against Ledare's rough estimate; transients against the block's own figure".into();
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

/// The review's table: a process of four slots, a ported line and a family
/// not ported yet in each part, and the crate's markdown of it, which is
/// table.py's too, as its unported slots have no rows.
fn reviewed() -> (String, Vec<(String, Vec<Slot>)>) {
    let mut guide = no_spec_line();
    guide.check = "Guide".into();
    guide.basis = Basis::GUIDELINE.into();
    let slots = vec![
        Slot::unported(Family::DRC, "drc", Basis::RULE, vec!["DRC".into()]),
        Slot::line(no_spec_line()),
        Slot::line(guide),
        Slot::unported(
            Family::G13,
            "g13",
            Basis::GUIDELINE,
            vec!["Relaxed metal line width".into()],
        ),
    ];
    let markdown = render(&table_of(&slots)).expect("rendered");
    (markdown, vec![("sky130A".into(), slots)])
}

/// Whether the gate finds a difference between `python` and `rust`.
fn refused(python: &str, rust: &str, slots: &[(String, Vec<Slot>)]) -> Vec<String> {
    let found = compare(python, rust, slots).problems;
    assert!(!found.is_empty(), "the gate passed a difference");
    found
}

/// The review's control: the same markdowns pass, and a ported row of
/// table.py's changed fails.
#[test]
fn the_reviewed_table_passes_alike() {
    let (markdown, slots) = reviewed();
    assert_eq!(
        compare(&markdown, &markdown, &slots).problems,
        Vec::<String>::new()
    );
    refused(
        &markdown.replace("None: nothing judges the block", "Changed"),
        &markdown,
        &slots,
    );
}

/// A ported row of the crate's markdown changed fails: the gate compares
/// the rows that the crate wrote, not its lines rendered again.
#[test]
fn a_changed_row_of_the_crates_fails() {
    let (markdown, slots) = reviewed();
    let found = refused(
        &markdown,
        &markdown.replace("None: nothing judges the block", "Changed"),
        &slots,
    );
    assert!(found.iter().any(|p| p.contains("rows differ")), "{found:?}");
}

/// Ported rows missing from the crate's markdown fail.
#[test]
fn rows_missing_from_the_crates_markdown_fail() {
    let (markdown, slots) = reviewed();
    let without = markdown
        .lines()
        .filter(|line| !line.starts_with("| Spec:") && !line.starts_with("| Guide:"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let found = refused(&markdown, &without, &slots);
    assert!(found.iter().any(|p| p.contains("has 0 rows")), "{found:?}");
}

/// The crate's markdown without its process's parts fails, as the review
/// cut it, a blank line after its introduction, and without it.
#[test]
fn the_crates_parts_missing_fail() {
    let (markdown, slots) = reviewed();
    let cut = markdown.split("\n## ").next().expect("a head").to_string() + "\n";
    refused(&markdown, &cut, &slots);
    let without = &markdown[..markdown.find("\n## sky130A rules").expect("rules")];
    let found = refused(&markdown, without, &slots);
    assert!(
        found.iter().any(|p| p.contains("the crate's parts")),
        "{found:?}"
    );
}

/// Parts in another order fail, on either side: Guidelines before Rules.
#[test]
fn parts_in_another_order_fail() {
    let (markdown, slots) = reviewed();
    let rules = markdown.find("\n## sky130A rules").expect("rules");
    let guidelines = markdown
        .find("\n## sky130A guidelines")
        .expect("guidelines");
    let swapped = format!(
        "{}{}\n{}",
        &markdown[..rules],
        markdown[guidelines..].trim_end_matches('\n'),
        &markdown[rules..guidelines]
    );
    assert_ne!(swapped, markdown);
    for (python, rust, whose) in [
        (&swapped, &markdown, "table.py's parts"),
        (&markdown, &swapped, "the crate's parts"),
    ] {
        let found = refused(python, rust, &slots);
        assert!(found.iter().any(|p| p.contains(whose)), "{found:?}");
    }
}

/// A part twice fails, on either side, though the first is alike: here a
/// second Rules of table.py's whose ported row differs.
#[test]
fn a_part_twice_fails() {
    let (markdown, slots) = reviewed();
    let rules = &markdown[markdown.find("\n## sky130A rules").expect("rules")
        ..markdown
            .find("\n## sky130A guidelines")
            .expect("guidelines")];
    let twice = markdown.clone() + &rules.replace("None: nothing judges", "Changed");
    for (python, rust) in [(&twice, &markdown), (&markdown, &twice)] {
        let found = refused(python, rust, &slots);
        assert!(found.iter().any(|p| p.contains("each once")), "{found:?}");
    }
}

/// The bytes that neither table's lines say are compared, on either side:
/// a missing final newline, one more, a blank line more, the header
/// changed, a heading of no counts after its colon, and a line where a row
/// should be.
#[test]
fn the_framing_bytes_are_compared() {
    let (markdown, slots) = reviewed();
    let changes = [
        markdown.trim_end_matches('\n').to_string(),
        format!("{markdown}\n"),
        markdown.replacen("\n\n## sky130A rules", "\n\n\n## sky130A rules", 1),
        markdown.replacen(
            "| Check | Result | What checked it |",
            "| Check | Result | By |",
            1,
        ),
        markdown.replacen("## sky130A rules: 1 Unchecked", "## sky130A rules: ", 1),
        markdown.replacen("| Spec: Unchecked", "Spec: Unchecked", 1),
        markdown.replacen("# Sign-off of //t:t", "# Sign-off of //t:t ", 1),
    ];
    for changed in &changes {
        assert_ne!(changed, &markdown);
        let found = refused(changed, &markdown, &slots);
        assert!(
            found
                .iter()
                .any(|p| p.contains("table.py's markdown") || p.contains("first lines")),
            "{found:?}"
        );
        let found = refused(&markdown, changed, &slots);
        assert!(
            found
                .iter()
                .any(|p| p.contains("the crate's markdown") || p.contains("first lines")),
            "{found:?}"
        );
    }
}

/// A row that two slots could own fails, rather than going to the first:
/// table.py's spec-held guideline titled as the matching guidance, whose
/// slot the crate rates Unlisted, after the matching guidance's row, whose
/// family isn't ported yet.
#[test]
fn a_row_that_two_lines_could_own_fails() {
    let mut matching = no_spec_line();
    matching.check = "Matching guidance".into();
    matching.basis = Basis::GUIDELINE.into();
    let mut held = matching.clone();
    held.key = "RESISTOR_SIZE".into();
    held.family = Family::SPEC_HELD.into();
    held.rating = UNLISTED.into();
    let slots = vec![
        Slot::line(no_spec_line()),
        Slot::unported(
            Family::MATCHING,
            "matching_guidance",
            Basis::GUIDELINE,
            vec!["Matching guidance".into()],
        ),
        Slot::unported_by(
            Family::PACKAGE_GUIDELINE,
            "package_guidelines",
            Basis::GUIDELINE,
            "The DRC package's guideline deck (",
        ),
        Slot::line(held),
    ];
    let rust = render(&table_of(&slots)).expect("rendered");
    let row = row(&Slot::line(matching).listed().expect("listed").clone()).expect("a row");
    let python = format!(
        "{rust}\n## sky130A guidelines\n\n{}\n{}\n{row}\n{row}\n",
        HEADER[0], HEADER[1]
    );
    let found = refused(&python, &rust, &[("sky130A".into(), slots)]);
    assert!(
        found.iter().any(|p| p.contains("could be of several")),
        "{found:?}"
    );
}

/// A check whose words read as another's rated is ambiguous, and fails:
/// "Matching guidance: OK, devices: OK" is "Matching guidance" rated OK
/// with ", devices: OK" after it, or "Matching guidance: OK, devices" rated
/// OK.
#[test]
fn a_check_whose_words_read_as_a_rating_fails() {
    let mut line = no_spec_line();
    line.check = "Matching guidance: OK, devices".into();
    line.basis = Basis::GUIDELINE.into();
    line.rating = UNLISTED.into();
    let slots = vec![
        Slot::line(no_spec_line()),
        Slot::unported(
            Family::MATCHING,
            "matching_guidance",
            Basis::GUIDELINE,
            vec!["Matching guidance".into()],
        ),
        Slot::line(line),
    ];
    let rust = render(&table_of(&slots)).expect("rendered");
    let python = format!(
        "{rust}\n## sky130A guidelines\n\n{}\n{}\n| Matching guidance: OK, devices: OK | result | by |\n",
        HEADER[0], HEADER[1]
    );
    let found = refused(&python, &rust, &[("sky130A".into(), slots)]);
    assert!(
        found.iter().any(|p| p.contains("could be of several")),
        "{found:?}"
    );
}

/// The crate's introduction may say no sentence that table.py's doesn't,
/// as its lines are some of table.py's; table.py's may say more.
#[test]
fn the_crates_introduction_says_no_more_than_table_pys() {
    let (markdown, slots) = reviewed();
    let more = markdown.replacen(INTRO, &format!("{INTRO} {ESTIMATES_INTRO}"), 1);
    assert_eq!(
        compare(&more, &markdown, &slots).problems,
        Vec::<String>::new()
    );
    let found = refused(&markdown, &more, &slots);
    assert!(
        found.iter().any(|p| p.contains("introduction says")),
        "{found:?}"
    );
}

/// A ported line's row twice in table.py's part fails, as does a row of the
/// crate's more than its listed lines, and the crate's rows in another
/// order than its lines'.
#[test]
fn rows_more_or_in_another_order_fail() {
    let mut first = no_spec_line();
    first.check = "Alpha".into();
    let slots = vec![Slot::line(first), Slot::line(no_spec_line())];
    let markdown = render(&table_of(&slots)).expect("rendered");
    let slots = vec![("sky130A".to_string(), slots)];
    assert_eq!(
        compare(&markdown, &markdown, &slots).problems,
        Vec::<String>::new()
    );
    let twice = markdown.replacen(SPEC_ROW, &format!("{SPEC_ROW}\n{SPEC_ROW}"), 1);
    let found = refused(&twice, &markdown, &slots);
    assert!(found.iter().any(|p| p.contains("2 rows of")), "{found:?}");
    let found = refused(&markdown, &twice, &slots);
    assert!(found.iter().any(|p| p.contains("has 3 rows")), "{found:?}");
    let alpha = markdown
        .lines()
        .find(|line| line.starts_with("| Alpha:"))
        .expect("a row")
        .to_string();
    let swapped = markdown.replacen(&format!("{alpha}\n"), "", 1).replacen(
        SPEC_ROW,
        &format!("{SPEC_ROW}\n{alpha}"),
        1,
    );
    let found = refused(&markdown, &swapped, &slots);
    assert!(
        found.iter().any(|p| p.contains("isn't of its line")),
        "{found:?}"
    );
    let found = refused(&swapped, &markdown, &slots);
    assert!(found.iter().any(|p| p.contains("comes after")), "{found:?}");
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
            item.as_bytes(),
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

/// The crate's heading and introduction are its lines', though its parts
/// aren't every slot's yet: a heading whose counts differ from its listed
/// lines', an introduction that says a sentence that none of them rests
/// on, and a Guidelines part of no line each fail.
#[test]
fn the_crates_headings_and_introduction_are_its_lines() {
    let (markdown, slots) = reviewed();
    let changes = [
        markdown.replacen(
            "## sky130A rules: 1 Unchecked",
            "## sky130A rules: 2 Unchecked",
            1,
        ),
        markdown.replacen(
            "## sky130A guidelines: 1 Unchecked",
            "## sky130A guidelines",
            1,
        ),
    ];
    for changed in &changes {
        assert_ne!(changed, &markdown);
        assert_eq!(
            compare(changed, &markdown, &slots).problems,
            Vec::<String>::new()
        );
        let found = refused(&markdown, changed, &slots);
        assert!(
            found.iter().any(|p| p.contains("heading isn't its lines'")),
            "{found:?}"
        );
    }
    let python = markdown.replacen(INTRO, &format!("{INTRO} {ESTIMATES_INTRO}"), 1);
    let found = refused(&python, &python, &slots);
    assert!(
        found
            .iter()
            .any(|p| p.contains("introduction isn't its lines'")),
        "{found:?}"
    );
    let rules_only = vec![(
        "sky130A".to_string(),
        slots[0]
            .1
            .iter()
            .filter(|slot| slot.basis == Basis::RULE)
            .cloned()
            .collect(),
    )];
    let guideline_rows = markdown
        .lines()
        .filter(|line| line.starts_with("| Guide:"))
        .collect::<Vec<_>>();
    let empty = markdown.replacen(&format!("{}\n", guideline_rows[0]), "", 1);
    let python = &markdown[..markdown
        .find("\n## sky130A guidelines")
        .expect("guidelines")];
    let found = refused(python, &empty, &rules_only);
    assert!(
        found
            .iter()
            .any(|p| p.contains("Guidelines part of no line")),
        "{found:?}"
    );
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
                item.as_bytes(),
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

/// A Guidelines part of no row fails on table.py's side too, where the
/// crate has none; table.py's Guidelines of rows of a family not ported yet
/// stays allowed (`ported_rows_compared_and_the_others_skipped`).
#[test]
fn an_empty_guidelines_part_of_table_pys_fails() {
    let slots = vec![
        Slot::line(no_spec_line()),
        Slot::unported(
            Family::G13,
            "g13",
            Basis::GUIDELINE,
            vec!["Relaxed metal line width".into()],
        ),
    ];
    let rust = render(&table_of(&slots)).expect("rendered");
    let slots = vec![("sky130A".to_string(), slots)];
    assert_eq!(compare(&rust, &rust, &slots).problems, Vec::<String>::new());
    let python = format!(
        "{rust}\n## sky130A guidelines\n\n{}\n{}\n",
        HEADER[0], HEADER[1]
    );
    let found = refused(&python, &rust, &slots);
    assert!(
        found
            .iter()
            .any(|p| p.contains("table.py has a Guidelines part of no row")),
        "{found:?}"
    );
}

/// A title that ends in whitespace is owned by its slot, as `_cell` writes
/// the whole first cell: "Resistor accuracy : OK".
#[test]
fn a_title_that_ends_in_whitespace() {
    for title in ["Resistor accuracy ", "Resistor accuracy\t"] {
        let mut line = no_spec_line();
        line.check = title.into();
        let slots = vec![("sky130A".to_string(), vec![Slot::line(line)])];
        let markdown = render(&table_of(&slots[0].1)).expect("rendered");
        assert!(markdown.contains("| Resistor accuracy : Unchecked |"));
        assert_eq!(
            compare(&markdown, &markdown, &slots).problems,
            Vec::<String>::new()
        );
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
    use report_rust_proto::ledare::{G13LineFinding, SignoffReport};
    let report = SignoffReport {
        g13_lines: vec![G13LineFinding {
            net: "clk".into(),
            layer: "m3".into(),
            target_width_nm: 310,
            drawn_width_nm: 280,
            ..Default::default()
        }],
        ..Default::default()
    };
    let decline: guidelines::Decline = ("G13".into(), vec![("G13_m3".into(), 1)], "load".into());
    let line = crate::relaxed::g13_line(&report, &[decline], 10, "a range", "").expect("a kind");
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
        b"M1.1",
        listing::Entry {
            why: "accepted".into(),
            at_most: Some(1.25),
        },
    );
    let mut listed_entries = listing::Dict::new();
    listed_entries.set(b"drc", entries);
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
    use report_rust_proto::ledare::{G13LineFinding, SignoffReport};
    let finding = |statement: &str, why: &str, drawn: i64| G13LineFinding {
        net: "clk".into(),
        layer: "m3".into(),
        statement: statement.into(),
        why: why.into(),
        target_width_nm: 310,
        drawn_width_nm: drawn,
        ..Default::default()
    };
    let report = SignoffReport {
        g13_lines: vec![
            finding("least_widths", "measured", 280),
            finding("outcome", "no room", 280),
            finding("", "", 0),
            finding("least_widths", "measured", 300),
        ],
        ..Default::default()
    };
    let decline: guidelines::Decline = ("G13".into(), vec![("G13_m3".into(), 1)], "load".into());
    let line = crate::relaxed::g13_line(&report, &[decline], 10, "a range", "").expect("a kind");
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
            b"M1.1",
            listing::Entry {
                why: "accepted".into(),
                at_most,
            },
        );
        let mut listed_entries = listing::Dict::new();
        listed_entries.set(b"drc", entries);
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
            devices: vec!["X1:M1".into(), "X1:M2".into()],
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
    broken.items[0].places[0].devices[0] = "X1:M9".into();
    let mut said = drc;
    said.sentences[0].words = "Density: a die's".into();
    // An omission of another family's, matching's "`M1/M2` not checked:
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
            name: "M1/M2".into(),
            level: "precise".into(),
            rules: vec![MatchingRule {
                rule: "no unrelated conductors".into(),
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
        "its rule `M1/M2: no unrelated conductors` falls short, which its words neither accept \
         nor name",
        |l| l.items[0].over = true,
    );
    refused_changed(&matching, "which its family names no item so", |l| {
        l.items[1].accepted_as = "M3/M4".into();
    });

    // G13: an outcome, an acceptance of its count, named by its item.
    let g13 = SignoffReport {
        cell: "toy".into(),
        g13_lines: vec![G13LineFinding {
            net: "vdd".into(),
            layer: "m1".into(),
            cell: "inner".into(),
            scope: "first".into(),
            statement: "outcome".into(),
            why: "kept".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let g13 = crate::relaxed::g13_line(&g13, &[], 10, "source", "").expect("a kind");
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
            name.as_bytes(),
            listing::Entry {
                why: "okay".into(),
                at_most: Some(2.0),
            },
        );
    }
    let mut listed = crate::inputs::Listed::default();
    listed.listed_entries.set(b"electromigration", entries);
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
