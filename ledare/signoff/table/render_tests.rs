// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The markdown of a table's data, as table_test.py's MainTest holds
//! table.py's: its first lines and the heading's form (test_it_prints_...),
//! the introduction's words (what a reader needs to read a row), the ratings' words
//! in Rules and Guidelines (test_rendered_table_uses_not_ok_...), and a pipe
//! in a reason escaped (test_a_pipe_in_a_reason_is_escaped). The heading's
//! counts are heading.rs's, tested there, and a table of every family's
//! lines whole_table_tests.rs's.

use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Line, Part, ProcessTable, Rating, Resting, SignoffTable, resting,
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
        rests_on_figure: resting.contains("against the PDK package's"),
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

/// The introduction says what a reader needs to read a row, the five
/// ratings a list item each, a ratio's direction and what isn't listed, and
/// sends the reader to the guide for the rest; its conditional paragraphs
/// say what isn't the foundry's sign-off.
#[test]
fn the_introduction_says_how_to_read_a_row() {
    for words in [
        "Rules and Guidelines separately:\n\n- **OK**: no issue found.\n",
        "\n- **Not OK**: a rule's check found one, even one that the block accepts.\n",
        "\n- **Not followed**: a guideline's check found one; also a guideline that the block declines, and cuts that it states remain single.\n",
        "\n- **Unchecked**: the block leaves it out,",
        "\n- **Unsupported**: Ledare can't check it yet (`docs/layout_coverage.md`).\n\n",
        "A ratio is the worst value's to its figure: above 1 exceeds a maximum, below 1 misses a minimum; the row says where a tolerance or the block's own figure still holds it.",
        "Not listed: the chip's checks,",
        "`docs/writing_a_block.md`, \"Sign-off tables\".",
    ] {
        assert!(INTRO.contains(words), "{words}");
    }
    assert!(ESTIMATES_INTRO.contains("is not the foundry's sign-off"));
    assert!(OWN_TRANSIENTS_INTRO.contains("the block's judgment, not the foundry's"));
    assert!(NOTE_INTRO.contains("ungraded observation"));
    for text in [INTRO, ESTIMATES_INTRO, OWN_TRANSIENTS_INTRO, NOTE_INTRO] {
        assert!(!text.contains("  ") && !text.ends_with('\n'), "{text}");
    }
    assert!(
        !ESTIMATES_INTRO.contains('\n')
            && !OWN_TRANSIENTS_INTRO.contains('\n')
            && !NOTE_INTRO.contains('\n')
    );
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
                "non-minimum size against the PDK package's rough estimate",
                "y",
                "z",
            )],
        ),
    ]))
    .expect("rendered");
    assert!(text.contains("| Matching: Not OK | "));
    assert!(text.contains(
        "| Matched pair size: Not followed, non-minimum size against the PDK package's rough estimate | "
    ));
    assert!(text.contains(&format!("{INTRO}\n\n{ESTIMATES_INTRO}\n")));
    assert!(text.contains("is not the foundry's sign-off;"));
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
    assert!(text.contains(&format!("{INTRO}\n\n{OWN_TRANSIENTS_INTRO}\n")));
    assert!(!text.contains(NOTE_INTRO));

    let note_line = line(
        "Fill mirrored across the middle",
        Basis::RULE,
        Rating::NOTE,
        "",
        "0 squares of the top cell's own fill mirrored across the middle, against 18 across the axis alone",
        "count action",
    );
    let note_text = render(&table(vec![part(Basis::RULE, "", vec![note_line])])).expect("rendered");
    assert!(note_text.contains(&format!("{INTRO}\n\n{NOTE_INTRO}\n")));
    assert!(note_text.contains("| Fill mirrored across the middle: Note | "));
}

/// The table says that sign-off's lines rest on the spec's netlist after
/// layout where a line says that a `pex` reduced its wiring, and not where the
/// netlist rests on another thing, as on the extractions that a `pex_overrides`
/// names, which sign-off doesn't simulate.
#[test]
fn reduced_wiring_is_every_simulated_lines() {
    let resting_on = |words: &str| {
        let mut spec = line("Spec", Basis::RULE, Rating::OK, words, "OK", "the spec");
        spec.rests_on = vec![Resting {
            words: words.to_string(),
            kind: resting::Kind::NETLIST.into(),
            ..Default::default()
        }];
        render(&table(vec![part(Basis::RULE, "", vec![spec])])).expect("rendered")
    };
    for how in [
        "reduced",
        "aggressively reduced",
        "reduced to capacitance alone",
    ] {
        let words = format!("after layout, with its extracted wiring {how}, from 176 nodes to 35");
        let text = resting_on(&words);
        assert!(
            text.contains(&format!("{INTRO}\n\n{WIRING_INTRO}\n")),
            "{how}"
        );
    }
    let children = "with the extracted wiring of a (//b:a) in full, by `pex_overrides`";
    assert!(!resting_on(children).contains(WIRING_INTRO));
    assert!(!WIRING_INTRO.contains("  ") && !WIRING_INTRO.contains('\n'));
}

/// A line without a rating, which would be Unlisted, a part without its
/// basis, or a table without its introduction is refused; `render` writes
/// `table.introduction`'s parts a blank line apart.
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
    assert!(rendered.contains("\n\nFirst.\n\nSecond.\n"));
}

/// Unimplemented checks declared by the PDK render in a single closed
/// `<details>` block at the end of the Markdown table, grouped by PDK, and
/// omitted altogether when no process has unimplemented entries.
#[test]
fn unimplemented_entries_render_in_closed_details_at_bottom() {
    use signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry;

    let mut tbl = table(vec![part(
        Basis::RULE,
        "1 OK",
        vec![line("LVS", Basis::RULE, Rating::OK, "", "Match", "netgen")],
    )]);
    let plain = render(&tbl).expect("plain");
    assert!(!plain.contains("<details>"), "{plain}");

    tbl.processes[0].unimplemented = vec![
        UnimplementedEntry {
            key: "aging".to_string(),
            check: "Aging".to_string(),
            reason: "The foundry publishes no aging model".to_string(),
            ..Default::default()
        },
        UnimplementedEntry {
            key: "self_heating".to_string(),
            check: "Self-heating".to_string(),
            reason: "No thermal\n  resistances".to_string(),
            ..Default::default()
        },
    ];
    let with_details = render(&tbl).expect("with details");
    let expected_suffix = "\n<details>\n<summary>Unchecked by the PDK</summary>\n\n\
        ### sky130A\n\n\
        - **Aging**: The foundry publishes no aging model\n\
        - **Self-heating**: No thermal resistances\n\n\
        </details>\n";
    assert!(
        with_details.ends_with(expected_suffix),
        "unexpected suffix:\n{with_details}"
    );
    assert!(
        !with_details.contains("| Aging:"),
        "unimplemented entry must not appear as a table row:\n{with_details}"
    );
}

/// HTML tags in an unimplemented entry's title or reason (such as a literal
/// `</details>`) are escaped so they cannot close the disclosure block early.
#[test]
fn unimplemented_disclosure_escapes_html_in_titles_and_reasons() {
    use signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry;

    let mut tbl = table(vec![part(
        Basis::RULE,
        "1 OK",
        vec![line("LVS", Basis::RULE, Rating::OK, "", "Match", "netgen")],
    )]);
    tbl.processes[0].unimplemented = vec![UnimplementedEntry {
        key: "custom_check".to_string(),
        check: "Title & <details>".to_string(),
        reason: "A </details> tag & <script>alert(1)</script> stay literal".to_string(),
        ..Default::default()
    }];
    let rendered = render(&tbl).expect("rendered");
    assert!(
        rendered.contains(
            "- **Title &amp; &lt;details&gt;**: A &lt;/details&gt; tag &amp; \
             &lt;script&gt;alert(1)&lt;/script&gt; stay literal\n"
        ),
        "unexpected rendered disclosure:\n{rendered}"
    );
    assert_eq!(
        rendered.matches("</details>").count(),
        1,
        "raw </details> must appear only once at the end:\n{rendered}"
    );
    assert!(rendered.ends_with("\n</details>\n"), "{rendered}");
}

/// Markdown in an unimplemented entry's title or reason renders as written:
/// no code span shows an entity, and no link, emphasis or strikethrough
/// forms. An underscore inside a word stays bare, so the bundled reasons'
/// text is unchanged.
#[test]
fn unimplemented_disclosure_keeps_markdown_literal() {
    use crate::render::disclosure_text;
    use signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry;

    let mut tbl = table(vec![part(
        Basis::RULE,
        "1 OK",
        vec![line("LVS", Basis::RULE, Rating::OK, "", "Match", "netgen")],
    )]);
    tbl.processes[0].unimplemented = vec![UnimplementedEntry {
        key: "custom_check".to_string(),
        check: "*Self* heating".to_string(),
        reason: "Deck lacks `<limit>` | see [notes](https://example.com)".to_string(),
        ..Default::default()
    }];
    let rendered = render(&tbl).expect("rendered");
    assert!(
        rendered.contains(
            "- **\\*Self\\* heating**: Deck lacks \\`&lt;limit&gt;\\` | see \
             \\[notes\\](https://example.com)\n"
        ),
        "unexpected rendered disclosure:\n{rendered}"
    );
    assert_eq!(
        disclosure_text("_a_ ~~b~~ c\\d known_issues x_ _y"),
        "\\_a\\_ \\~\\~b\\~\\~ c\\\\d known_issues x\\_ \\_y"
    );
    let bundled = "SkyWater publishes no guideline on butted taps: its latch-up rules \
                   beyond the tap distance are under NDA (known_issues, \"Latchup and soft \
                   design rules\")";
    assert_eq!(disclosure_text(bundled), bundled);
}
