// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_clock_alone_takes_a_complement() {
    for word in &PORT_WORDS {
        let names: Vec<&str> = word.keywords().iter().map(|keyword| keyword.name).collect();
        if word.word == "clock" {
            assert!(word.complement);
            assert_eq!(names, ["edge", "complement", "no_connect"]);
        } else {
            assert!(!word.complement, "{}", word.word);
            assert_eq!(names, ["edge", "no_connect"], "{}", word.word);
        }
        assert_eq!(PortWord::named(word.word), Some(word));
    }
    assert_eq!(PortWord::named("input"), None);
}

#[test]
fn a_port_left_without_its_keywords_is_at_no_edge_with_no_complement() {
    let port = INP.port(Name::port("a").expect("a name"), None, None);
    assert_eq!(port.name, "a");
    assert_eq!(port.direction.as_known(), Some(port::Direction::INPUT));
    assert_eq!(port.role.as_known(), Some(port::Role::SIGNAL));
    assert_eq!(port.edge.as_known(), Some(port::Edge::EDGE_UNSPECIFIED));
    assert_eq!(port.complement, "");
    // As the table says: `edge = None` and `complement = None`, unset.
    for keyword in CLOCK.keywords() {
        let written = keyword.written();
        match keyword.name {
            "edge" | "complement" => assert_eq!(written, format!("{} = None", keyword.name)),
            _ => assert_eq!(written, "no_connect = False"),
        }
    }
    let clock = CLOCK.port(
        Name::port("clk").expect("a name"),
        Some(port::Edge::TOP),
        Some(Name::port("clkb").expect("a name")),
    );
    assert_eq!(clock.edge.as_known(), Some(port::Edge::TOP));
    assert_eq!(clock.complement, "clkb");
}

#[test]
fn each_edge_is_its_word_both_ways() {
    for (word, edge) in EDGES {
        assert_eq!(edge_named(word), Some(edge));
        assert_eq!(edge_word(edge), Some(word));
    }
    assert_eq!(edge_word(port::Edge::EDGE_UNSPECIFIED), None);
    assert_eq!(edge_named("middle"), None);
}
