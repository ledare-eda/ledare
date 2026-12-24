// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_text_splits_at_its_last_slash() {
    let cases: [(&str, &[&str], &str); 6] = [
        ("mid", &[], "mid"),
        ("DUT/tail", &["DUT"], "tail"),
        ("DUT/X1/mid", &["DUT", "X1"], "mid"),
        ("DUT/X1/M1.d", &["DUT", "X1"], "M1.d"),
        ("DUT/XX1.mid.n0", &["DUT"], "XX1.mid.n0"),
        ("X1/M1+M2", &["X1"], "M1+M2"),
    ];
    for (text, path, leaf) in cases {
        let reference = Reference::split(text);
        assert_eq!(reference.path, path, "{text}");
        assert_eq!(reference.leaf, leaf, "{text}");
        assert_eq!(reference.to_string(), text);
    }
}

#[test]
fn a_split_keeps_empty_parts_for_its_reader() {
    let reference = Reference::split("DUT//x/");
    assert_eq!(reference.path, ["DUT", "", "x"]);
    assert_eq!(reference.leaf, "");
    assert_eq!(reference.parts(), ["DUT", "", "x", ""]);
    assert_eq!(reference.to_string(), "DUT//x/");
    assert_eq!(Reference::split("").parts(), [""]);
}

#[test]
fn the_parts_are_the_texts_split_at_every_slash() {
    for text in ["", "a", "a/b", "DUT/X1/M1.d", "/x", "x/", "a//b"] {
        assert_eq!(
            Reference::split(text).parts(),
            text.split(INSIDE).collect::<Vec<_>>(),
            "{text:?}"
        );
    }
}

#[test]
fn a_connection_splits_at_its_first_dot() {
    assert_eq!(
        ConnectionForm::split("M1.d"),
        Some(ConnectionForm {
            part: "M1",
            name: "d"
        })
    );
    assert_eq!(
        ConnectionForm::split("M1.d.x"),
        Some(ConnectionForm {
            part: "M1",
            name: "d.x"
        })
    );
    assert_eq!(ConnectionForm::split("mid"), None);
    assert_eq!(ConnectionForm::split(".d").map(|p| p.part), Some(""));
}

#[test]
fn the_writers_write_what_the_readers_read() {
    assert_eq!(join(["DUT", "X1", "mid"]), "DUT/X1/mid");
    assert_eq!(join(Vec::<String>::new()), "");
    assert_eq!(connection("M1", "d"), "M1.d");
    assert_eq!(group(["M1", "M2", "M3"]), "M1+M2+M3");
    for leaf in ["mid", "d[3]", "M1.d", "XC.outn", "M1+M2"] {
        assert_eq!(Leaf::parse(leaf).unwrap().to_string(), leaf);
    }
}

#[test]
fn a_leaf_is_an_identifier_a_connection_or_a_group() {
    assert_eq!(Leaf::parse("mid"), Ok(Leaf::Identifier("mid")));
    assert_eq!(Leaf::parse("d[3]"), Ok(Leaf::Identifier("d[3]")));
    assert_eq!(Leaf::parse("M3"), Ok(Leaf::Identifier("M3")));
    assert_eq!(
        Leaf::parse("XC.outn"),
        Ok(Leaf::Connection(ConnectionForm {
            part: "XC",
            name: "outn"
        }))
    );
    assert_eq!(
        Leaf::parse("M1+M2+M3"),
        Ok(Leaf::Group(vec!["M1", "M2", "M3"]))
    );
}

#[test]
fn a_leaf_of_no_form_is_refused_with_why() {
    let cases: [(&str, Why); 10] = [
        ("", Why::Empty),
        ("a/b", Why::Inside),
        ("M1+", Why::Member(String::new())),
        ("M1+M2.g", Why::Member("M2.g".to_string())),
        ("M1+d[3]", Why::Member("d[3]".to_string())),
        ("M1.d.x", Why::ConnectionName("d.x".to_string())),
        // A connection is an identifier of no brackets, as the drawing's
        // connection form is: a bus's brackets are a net's alone.
        ("X1.d[3]", Why::ConnectionName("d[3]".to_string())),
        (".d", Why::Part(String::new())),
        ("d[3].x", Why::Part("d[3]".to_string())),
        ("1x", Why::Identifier),
    ];
    for (leaf, why) in cases {
        assert_eq!(Leaf::parse(leaf), Err(Refusal::new(leaf, why)), "{leaf:?}");
    }
}

#[test]
fn a_connection_of_brackets_splits_but_is_of_no_form() {
    // The terminal's walk splits a leaf without asking its form, so that
    // what it refuses is refused in its own words, as before.
    assert_eq!(
        ConnectionForm::split("X1.d[3]"),
        Some(ConnectionForm {
            part: "X1",
            name: "d[3]"
        })
    );
    assert_eq!(
        Reference::parse("DUT/X1.d[3]"),
        Err(Refusal::new(
            "DUT/X1.d[3]",
            Why::ConnectionName("d[3]".to_string())
        ))
    );
    assert_eq!(Leaf::parse("d[3]"), Ok(Leaf::Identifier("d[3]")));
}

#[test]
fn a_text_of_no_form_is_refused_as_a_whole() {
    assert_eq!(
        Reference::parse("DUT/X1/M3.g"),
        Ok((
            vec!["DUT", "X1"],
            Leaf::Connection(ConnectionForm {
                part: "M3",
                name: "g"
            })
        ))
    );
    assert_eq!(
        Reference::parse("DUT/X1.a/mid"),
        Err(Refusal::new(
            "DUT/X1.a/mid",
            Why::Instance("X1.a".to_string())
        ))
    );
    let refusal = Reference::parse("X1/M1+M2.g").unwrap_err();
    assert_eq!(
        refusal.to_string(),
        format!("'X1/M1+M2.g' is of no form: 'M2.g' is no device's name; {FORMS}")
    );
}
