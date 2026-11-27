//! The markdown of a table's data, as table_test.py's MainTest holds
//! table.py's: its first lines and the heading's form (test_it_prints_...),
//! the introduction's words (test_the_introduction_...), the ratings' words
//! in Rules and Guidelines (test_rendered_table_uses_not_ok_...), and a pipe
//! in a reason escaped (test_a_pipe_in_a_reason_is_escaped). The heading's
//! counts are heading.rs's, tested there, and a table of every family's
//! lines whole_table_tests.rs's.

use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Line, Part, ProcessTable, Rating, SignoffTable,
};

use super::*;

const TARGET: &str = "//blocks/toy:toy_signoff_table";
const BLOCK: &str = "//blocks/toy:toy";

fn line(check: &str, basis: Basis, rating: Rating, resting: &str, result: &str, by: &str) -> Line {
    Line {
        check: check.to_string(),
        basis: basis.into(),
        rating: rating.into(),
        resting: resting.to_string(),
        rests_on_figure: resting.contains("against Ledare's"),
        result: result.to_string(),
        by: by.to_string(),
        ..Default::default()
    }
}

fn table(parts: Vec<Part>) -> SignoffTable {
    let processes = vec![ProcessTable {
        pdk: "sky130A".to_string(),
        parts,
        ..Default::default()
    }];
    let intro = introduction(&processes);
    SignoffTable {
        target: TARGET.to_string(),
        block: BLOCK.to_string(),
        processes,
        introduction: intro,
        ..Default::default()
    }
}

fn part(basis: Basis, summary: &str, lines: Vec<Line>) -> Part {
    Part {
        basis: basis.into(),
        summary: summary.to_string(),
        lines,
        ..Default::default()
    }
}

/// MainTest.test_it_prints_the_table_of_the_reports, of the frame: the
/// comment that names the binary, the title, a part's heading with its
/// counts, the table's header and a row.
#[test]
fn it_prints_the_table() {
    let text = render(&table(vec![part(
        Basis::RULE,
        "1 OK",
        vec![line(
            "Tap distance",
            Basis::RULE,
            Rating::OK,
            "",
            "Worst 0.32 of 15 µm, `M3`",
            "the source",
        )],
    )]))
    .expect("rendered");
    assert!(text.starts_with(&format!(
        "<!-- Rendered by `bazel run {TARGET}`. -->\n\n# Sign-off of {BLOCK}\n\n{INTRO}\n"
    )));
    assert!(text.contains(
        "\n## sky130A rules: 1 OK\n\n| Check | Result | What checked it |\n|---|---|---|\n\
         | Tap distance: OK | Worst 0.32 of 15 µm, `M3` | the source |\n"
    ));
    assert!(text.ends_with("|\n") && !text.contains("Unlisted"));
}

/// MainTest.test_the_introduction_sends_the_reader_to_the_exceptions_file.
#[test]
fn the_introduction_sends_the_reader_to_the_exceptions_file() {
    for words in [
        "Not OK where a rule's check identified one, also one that the block accepts in its \
         exceptions file;",
        "declined guidelines, with their reason and exact finding pin in its exceptions file;",
        "Unchecked where the block leaves it unchecked, as its exceptions file lists,",
        "Unchecked where the block's BUILD.bazel leaves the rest",
    ] {
        assert!(INTRO.contains(words), "{words}");
    }
    assert!(!INTRO.contains("  ") && !ESTIMATES_INTRO.contains("  "));
    assert!(!OWN_TRANSIENTS_INTRO.contains("  "));
}

/// MainTest.test_rendered_table_uses_not_ok_in_rules_and_not_followed_in_
/// guidelines, of the rows and the introduction: Not OK in Rules, Not
/// followed in Guidelines, what follows a rating after it, and the
/// estimates' sentence where a line rests on one.
#[test]
fn not_ok_in_rules_and_not_followed_in_guidelines() {
    let text = render(&table(vec![
        part(
            Basis::RULE,
            "",
            vec![line(
                "Matching",
                Basis::RULE,
                Rating::NOT_OK,
                "",
                "Every other rule met",
                "x",
            )],
        ),
        part(
            Basis::GUIDELINE,
            "",
            vec![line(
                "Matched pair size",
                Basis::GUIDELINE,
                Rating::NOT_FOLLOWED,
                "non-minimum size against Ledare's rough estimate",
                "y",
                "z",
            )],
        ),
    ]))
    .expect("rendered");
    assert!(text.contains("| Matching: Not OK | "));
    assert!(text.contains(
        "| Matched pair size: Not followed, non-minimum size against Ledare's rough estimate | "
    ));
    assert!(text.contains(&format!("{INTRO} {ESTIMATES_INTRO}\n")));
    assert!(text.contains("within OK, Not OK and Not followed."));
    assert!(text.contains("\n## sky130A rules\n") && text.contains("\n## sky130A guidelines\n"));
}

/// MainTest.test_a_pipe_in_a_reason_is_escaped, and a cell's words joined
/// by a space as Python's `str.split` splits them.
#[test]
fn a_cell_is_one_line_its_pipes_escaped() {
    assert_eq!(cell("a | in it"), "a \\| in it");
    assert_eq!(cell("  a\n\tb\u{a0}c\u{2028}d  "), "a b c d");
    assert_eq!(cell(""), "");
}

/// The introduction adds the block's own transients' sentence after the
/// estimates', where a line rests on each.
#[test]
fn the_introductions_sentences() {
    let mut own = line(
        "Voltages: transients",
        Basis::RULE,
        Rating::OK,
        "transients against the \
        block's own figure",
        "",
        "",
    );
    own.own_transients = true;
    let text = render(&table(vec![part(Basis::RULE, "", vec![own])])).expect("rendered");
    assert!(text.contains(&format!("{INTRO} {OWN_TRANSIENTS_INTRO}\n")));
}

/// A line without a rating, which would be Unlisted, a part without its
/// basis, or a table without its introduction is refused; `render` writes
/// `table.introduction` joined by a space.
#[test]
fn what_it_refuses() {
    let unrated = Line {
        check: "LVS".to_string(),
        basis: Basis::RULE.into(),
        ..Default::default()
    };
    assert!(render(&table(vec![part(Basis::RULE, "", vec![unrated])])).is_err());
    assert!(render(&table(vec![Part::default()])).is_err());
    let mut without_intro = table(vec![part(Basis::RULE, "", vec![])]);
    without_intro.introduction.clear();
    assert_eq!(
        render(&without_intro),
        Err("a table without its introduction".to_string())
    );
    without_intro.introduction = vec!["First.".into(), "Second.".into()];
    let rendered = render(&without_intro).expect("rendered");
    assert!(rendered.contains("\n\nFirst. Second.\n"));
}
