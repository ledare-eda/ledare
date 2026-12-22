// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_clock_alone_takes_a_complement() {
    for word in &PORT_WORDS {
        let names: Vec<&str> = word.keywords().iter().map(|keyword| keyword.name).collect();
        if word.word == "clock" {
            assert!(word.complement);
            assert_eq!(names, ["complement", "no_connect"]);
        } else {
            assert!(!word.complement, "{}", word.word);
            assert_eq!(names, ["no_connect"], "{}", word.word);
        }
        assert_eq!(PortWord::named(word.word), Some(word));
    }
    assert_eq!(PortWord::named("input"), None);
}

#[test]
fn a_port_left_without_its_keywords_has_no_complement() {
    let port = INP.port(Name::port("a").expect("a name"), None);
    assert_eq!(port.name, "a");
    assert_eq!(port.direction.as_known(), Some(port::Direction::INPUT));
    assert_eq!(port.role.as_known(), Some(port::Role::SIGNAL));
    assert_eq!(port.complement, "");
    // As the table says: `complement = None`, unset.
    for keyword in CLOCK.keywords() {
        let written = keyword.written();
        match keyword.name {
            "complement" => assert_eq!(written, "complement = None"),
            _ => assert_eq!(written, "no_connect = False"),
        }
    }
    let clock = CLOCK.port(
        Name::port("clk").expect("a name"),
        Some(Name::port("clkb").expect("a name")),
    );
    assert_eq!(clock.complement, "clkb");
}
