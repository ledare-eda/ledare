// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of printing: the canonical text, that it reads back to the document
//! that it prints, and a `why`'s prose.

use formulas::print::quote;

use crate::tests::fixtures::{file, schema, without_ranges};
use crate::*;

#[test]
fn print_reads_back_to_the_same_document() {
    let text = file(
        "a = p().count\nb = (a + 1) * 2 - -a\n",
        "        require(b > 0 and (a == 1 or not p().doubled), why = \"w\"),\n",
    );
    let schema = schema();
    let document = read(&text, &schema).unwrap();
    let printed = print(&document);
    assert_eq!(printed, text);
    assert_eq!(
        without_ranges(&read(&printed, &schema).unwrap()),
        without_ranges(&document)
    );
}

#[test]
fn print_writes_the_canonical_text() {
    let text = "layout(frames=[frame(columns=[left_end(top), vss:=column(net('vss'), \
                to=['top','bottom']), right_end(top)], rows=[top:=rail(net('vss'), via(vss))], \
                straps=[], symmetry=[mirror_x(columns={vss: vss})])])";
    let expected = "layout(
    frames = [
        frame(
            columns = [
                left_end(top),
                vss := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
                right_end(top),
            ],
            rows = [
                top := rail(net(\"vss\"), vss),
            ],
            symmetry = [
                mirror_x(columns = {vss: vss}),
            ],
        ),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    assert_eq!(print(&document), expected);
    assert_eq!(format(text).unwrap(), expected);
}

#[test]
fn the_file_comment_precedes_the_note_and_stays_out_of_derived_sources() {
    let body = format!("\"\"\"Diagram note.\"\"\"\n\n{}", file("", ""));
    let text = format!("\n  #Reference layout \t\n\n#  Drawn by hand.\n{body}");
    let schema = schema();
    let document = read(&text, &schema).unwrap();
    assert_eq!(
        document.file_comment,
        ["Reference layout", " Drawn by hand."]
    );
    assert_eq!(document.note.as_ref().unwrap().value, "Diagram note.");
    let expected = format!(
        "# Reference layout\n#  Drawn by hand.\n\n{}",
        format(&body).unwrap(),
    );
    assert_eq!(print(&document), expected);
    assert_eq!(format(&text), Ok(expected.clone()));
    assert_eq!(format(&expected), Ok(expected));
    let without_comment = read(&body, &schema).unwrap();
    assert_eq!(
        crate::print::derived(&document, None),
        crate::print::derived(&without_comment, None)
    );
}

#[test]
fn print_breaks_what_does_not_fit() {
    let long = "x".repeat(60);
    let text = file(
        &format!(
            "{long} = p().count == 1 and p().doubled and p().gap > 2 and p().unit.fingers > 1\n"
        ),
        &format!("        require({long}, why = \"w\"),\n"),
    );
    let printed = print(&read(&text, &schema()).unwrap());
    assert!(printed.starts_with(&format!(
        "{long} = (\n    p().count == 1\n    and p().doubled\n    and p().gap > 2\n    and \
         p().unit.fingers > 1\n)\n"
    )));
}

#[test]
fn print_round_trips_mirror_y_columns_and_omits_empty() {
    let with_columns = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
                a := column(net(\"outn\"), to = \"top\"),
                b := column(net(\"outp\"), to = \"bottom\"),
            ],
            rows = [
                t_up := track(wire(net(\"outn\"), contacts(upper), a)),
                upper := row(\"M1\", sd = \"up\"),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(net(\"outp\"), contacts(lower), b)),
            ],
            symmetry = [
                mirror_y(
                    nets = {net(\"outn\"): net(\"outp\")},
                    columns = {a: b},
                    within = [t_up, t_dn],
                ),
            ],
        ),
    ],
)
";
    let schema = schema();
    let doc = read(with_columns, &schema).unwrap();
    let printed = print(&doc);
    assert_eq!(printed, with_columns);
    assert_eq!(format(with_columns).unwrap(), with_columns);
    assert_eq!(
        without_ranges(&read(&printed, &schema).unwrap()),
        without_ranges(&doc)
    );
    // An empty `columns = {}` prints without `columns`, keeping existing
    // `mirror_y` statements byte-identical.
    let empty = with_columns.replace("columns = {a: b},", "columns = {},");
    let formatted = format(&empty).unwrap();
    assert!(
        formatted
            .contains("mirror_y(nets = {net(\"outn\"): net(\"outp\")}, within = [t_up, t_dn])"),
        "{formatted}"
    );
    assert!(!formatted.contains("columns = {"), "{formatted}");
}

// ---------------------------------------------------------------------------
// A `why`'s prose (stick_format.md, "Formatting"; ledare/file_format/prose).
// ---------------------------------------------------------------------------

/// A file whose rail's `why` and statement's `why` are `why`, each written
/// as it is.
fn file_of_whys(why: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [left_end(top), vss := column(net(\"vss\")), right_end(top)],
            rows = [top := rail(net(\"vss\"), vss, why = {why})],
        ),
    ],
    statements = [
        require(True, why = {why}),
    ],
)
"
    )
}

/// The `why`s of `document`'s rail and statement, which are alike.
fn whys(document: &Document) -> String {
    let rail = match &document.layout.frames[0].thing.rows[0] {
        RowsEntry::Rail(rail) => rail.thing.entry.why.as_ref().unwrap().value.clone(),
        other => panic!("{other:?}"),
    };
    let statement = document.layout.statements[0].entry.why.as_ref().unwrap();
    assert_eq!(rail, statement.value);
    rail
}

/// What a document whose `why`s are `value` prints as, held to read back as
/// itself and to print again as itself, with the schema and without.
fn printed_why(value: &str) -> String {
    let schema = schema();
    let mut document = read(&file_of_whys("\"x\""), &schema).unwrap();
    if let RowsEntry::Rail(rail) = &mut document.layout.frames[0].thing.rows[0] {
        rail.thing.entry.why.as_mut().unwrap().value = value.to_string();
    }
    document.layout.statements[0]
        .entry
        .why
        .as_mut()
        .unwrap()
        .value = value.to_string();
    let text = print(&document);
    let again = read(&text, &schema).unwrap_or_else(|d| panic!("{d:?}\n{text}"));
    assert_eq!(whys(&again), value, "{text}");
    assert_eq!(without_ranges(&again), without_ranges(&document), "{text}");
    assert_eq!(print(&again), text);
    assert_eq!(format(&text).as_deref(), Ok(text.as_str()));
    text
}

#[test]
fn a_long_why_is_a_block_at_its_keyword_s_indent() {
    let value = "the ports' straps over the cell's height stand near the axis, over the quads' and the \
                 mirror's gates, and vss's strap fits between none of their gates";
    let text = printed_why(value);
    let expected = "layout(
    frames = [
        frame(
            columns = [
                left_end(top),
                vss := column(net(\"vss\")),
                right_end(top),
            ],
            rows = [
                top := rail(
                    net(\"vss\"),
                    vss,
                    why = \"\"\"
                        the ports' straps over the cell's height stand near the axis, over the
                        quads' and the mirror's gates, and vss's strap fits between none of their
                        gates
                    \"\"\",
                ),
            ],
        ),
    ],
    statements = [
        require(
            True,
            why = \"\"\"
                the ports' straps over the cell's height stand near the axis, over the quads' and
                the mirror's gates, and vss's strap fits between none of their gates
            \"\"\",
        ),
    ],
)
";
    assert_eq!(text, expected);
    for line in text.lines() {
        assert!(line.chars().count() <= WIDTH, "{line:?}");
    }
}

#[test]
fn a_why_is_a_block_from_the_width_on() {
    // `            why = "...",` is 21 characters and the string's: 79 fit in
    // 100, and 80 don't.
    for (length, block) in [(79, false), (80, true)] {
        let value = format!("{} {}", "a".repeat(39), "b".repeat(length - 40));
        let text = printed_why(&value);
        assert_eq!(
            text.contains(&format!("\n            why = \"{value}\",\n")),
            !block,
            "{text}"
        );
        assert_eq!(
            text.contains("\n            why = \"\"\"\n"),
            block,
            "{text}"
        );
    }
}

#[test]
fn a_why_of_paragraphs_is_a_block_and_breaks_what_holds_it() {
    let text = printed_why("One.\n\nTwo.");
    assert!(
        text.contains(
            "        require(\n            True,\n            why = \"\"\"\n                One.\n\n                Two.\n            \"\"\",\n        ),\n"
        ),
        "{text}"
    );
    assert!(text.contains("            rows = [\n                top := rail(\n"));
}

#[test]
fn a_long_why_that_no_block_writes_exactly_stays_on_one_line() {
    let words = "word ".repeat(30);
    let words = words.trim_end();
    for value in [
        format!(" {words}"),
        format!("{words} "),
        format!("word  {words}"),
        format!("word\t{words}"),
        format!("word\n{words}"),
        format!("word\n\n\n{words}"),
        format!("word \\ {words}"),
        format!("word \"\"\" {words}"),
        format!("word\u{a0}{words}"),
        format!("word\u{1}{words}"),
    ] {
        assert!(!prose_blocks::wrap_safe(&value), "{value:?}");
        let text = printed_why(&value);
        assert!(
            text.contains(&format!("\n            why = {},\n", quote(&value))),
            "{text}"
        );
        assert!(!text.contains("\"\"\"\n"), "{text}");
    }
}

#[test]
fn a_hand_written_block_formats_as_its_canonical_text() {
    let untidy = file_of_whys(
        "'''\n\n   The text,   untidy,\twritten\r\n  over lines,\n\n\n  \t \n and in two paragraphs.   '''",
    );
    let text = format(&untidy).unwrap();
    assert!(
        text.contains(
            "        require(\n            True,\n            why = \"\"\"\n                The text, untidy, written over lines,\n\n                and in two paragraphs.\n            \"\"\",\n        ),\n"
        ),
        "{text}"
    );
    assert_eq!(format(&text).as_deref(), Ok(text.as_str()));
    let schema = schema();
    assert_eq!(
        whys(&read(&untidy, &schema).unwrap()),
        whys(&read(&text, &schema).unwrap())
    );
    // A block as the shared rule's tests write one by hand reads as its
    // value, and formats as a document of that value prints.
    let words = "word ".repeat(40);
    for value in ["One.", "One.\n\nTwo, and three.", words.trim_end()] {
        let hand = prose_blocks::untidy(value, "", "", "").join("\n");
        let document = read(&file_of_whys(&hand), &schema).unwrap();
        assert_eq!(whys(&document), value, "{hand}");
        assert_eq!(format(&file_of_whys(&hand)), Ok(printed_why(value)));
    }
}
