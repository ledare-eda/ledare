// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn reference(kind: Kind, name: &str) -> Reference {
    Reference {
        kind,
        name: name.to_string(),
    }
}

#[test]
fn a_kinds_word_names_it_back() {
    for kind in Kind::ALL {
        assert_eq!(Kind::named(kind.word(), kind.example()), Some(kind));
        assert!(Kind::is_word(kind.word()));
    }
    assert_eq!(Kind::named("pin", "M1.d"), None);
    // A port is the block's own or a part's by the dot in its name.
    assert_eq!(Kind::named("port", "y"), Some(Kind::OwnPort));
    assert_eq!(Kind::named("port", "DUT/X1.y"), Some(Kind::PartPort));
}

#[test]
fn a_reference_is_written_as_its_author_writes_it() {
    assert_eq!(reference(Kind::Net, "M1.d").to_string(), "net(\"M1.d\")");
    assert_eq!(
        reference(Kind::Net, "a\"\\\n").to_string(),
        "net(\"a\\\"\\\\\\n\")"
    );
    assert_eq!(
        reference(Kind::Net, "a\t\u{7}").to_string(),
        "net(\"a\\t\\u0007\")"
    );
}

#[test]
fn a_name_is_of_its_kinds_form() {
    use Reach::{Inside, Local};
    for (kind, name, reach) in [
        (Kind::Net, "tail", Local),
        (Kind::Net, "d[3]", Local),
        (Kind::Net, "M1.d", Local),
        (Kind::Net, "DUT/X1/mid", Inside),
        (Kind::Terminal, "M1.d", Local),
        (Kind::PartPort, "X1.y", Local),
        (Kind::PartPort, "DUT/X1.out", Inside),
        (Kind::Part, "M1", Local),
        (Kind::Part, "X3/X1/M1", Inside),
        (Kind::OwnPort, "inp", Local),
        (Kind::PortGroup, "bottom_plates", Local),
        (Kind::DutPortGroup, "outputs", Local),
        (Kind::Source, "VDD", Local),
        (Kind::ExtractedNet, "DUT/opb.t3", Inside),
        (Kind::ExtractedNet, "DUT/a_12_30#", Inside),
    ] {
        assert_eq!(kind.check(name, reach), Ok(()), "{kind:?} {name}");
    }
}

#[test]
fn a_name_of_another_form_is_refused_with_why() {
    use Reach::{Inside, Local};
    for (kind, name, reach, why) in [
        (
            Kind::Net,
            "X1/mid",
            Local,
            "`net(\"X1/mid\")` names no net: `/` reaches inside a part, and what stands here is \
             of the scope that the file describes",
        ),
        (
            Kind::Net,
            "",
            Local,
            "`net(\"\")` names no net: it is empty",
        ),
        (
            Kind::Net,
            "b-1",
            Local,
            "`net(\"b-1\")` names no net: a name is a letter or `_`, then letters, digits, `_`, \
             `[` and `]`",
        ),
        (
            Kind::Net,
            "a.b.c",
            Local,
            "`net(\"a.b.c\")` names no net: it has a dot only where a terminal or a port \
             names it, `M1.d`",
        ),
        (
            Kind::OwnPort,
            "clk b",
            Local,
            "`port(\"clk b\")` names no port of the block: a name is a letter or `_`, then letters, digits \
             and `_`",
        ),
        (
            Kind::Net,
            "M1+M2",
            Local,
            "`net(\"M1+M2\")` names no net: `+` joins a matched group's members",
        ),
        (
            Kind::Net,
            "tail\n",
            Local,
            "`net(\"tail\\n\")` names no net: a name is one line",
        ),
        (
            Kind::Terminal,
            "M1",
            Local,
            "`term(\"M1\")` names no terminal: a terminal is its device, a dot and its name, `M1.d`",
        ),
        (
            Kind::Terminal,
            "3a/M1.d",
            Inside,
            "`term(\"3a/M1.d\")` names no terminal: '3a' is no instance's name",
        ),
        (
            Kind::Part,
            "M1.d",
            Local,
            "`part(\"M1.d\")` names no part: a name is a letter or `_`, then letters, digits \
             and `_`",
        ),
        (
            Kind::PortGroup,
            "a b",
            Local,
            "`port_group(\"a b\")` names no port group: a name is a letter or `_`, then letters, \
             digits and `_`",
        ),
        (
            Kind::ExtractedNet,
            "DUT/",
            Inside,
            "`extracted_net(\"DUT/\")` names no extracted net: a net's name is one word",
        ),
    ] {
        assert_eq!(kind.check(name, reach), Err(why.to_string()));
    }
}

#[test]
fn a_string_is_refused_with_the_kind_to_write() {
    let wanted = Wanted {
        what: "`symmetric`'s `a`",
        kinds: &[Kind::Part],
        reach: Reach::Local,
    };
    assert_eq!(
        wanted.refusal(Given::Str("M1")),
        "`symmetric`'s `a` takes a part, not a string: write `part(\"M1\")`"
    );
    // A string that is no part's name is no part to suggest.
    assert_eq!(
        wanted.refusal(Given::Str("M1.d")),
        "`symmetric`'s `a` takes a part, not a string: write `part(\"M1\")`"
    );
    assert_eq!(
        wanted.refusal(Given::Other("an int")),
        "`symmetric`'s `a` takes a part, not an int: write `part(\"M1\")`"
    );
}

#[test]
fn an_argument_of_several_kinds_shows_each() {
    let wanted = Wanted {
        what: "a probe",
        kinds: &[Kind::Net, Kind::Terminal, Kind::PartPort],
        reach: Reach::Inside,
    };
    assert_eq!(
        wanted.refusal(Given::Str("DUT/M1.d")),
        "a probe takes a net, a terminal or a port of a part, not a string: write \
         `net(\"DUT/M1.d\")`, `term(\"DUT/M1.d\")` or `port(\"DUT/M1.d\")`"
    );
    // No connection of a part has the name `tail`.
    assert_eq!(
        wanted.refusal(Given::Str("tail")),
        "a probe takes a net, a terminal or a port of a part, not a string: write \
         `net(\"tail\")`"
    );
}

#[test]
fn another_kind_is_refused_without_a_guess_at_its_name() {
    let wanted = Wanted {
        what: "`supply`",
        kinds: &[Kind::Source],
        reach: Reach::Local,
    };
    assert_eq!(
        wanted.check(&reference(Kind::Net, "VDD")),
        Err("`supply` takes a source, and `net(\"VDD\")` is a net".to_string())
    );
    assert_eq!(wanted.check(&reference(Kind::Source, "VDD")), Ok(()));
    assert_eq!(
        wanted.check(&reference(Kind::Source, "X1/VDD")),
        Err(
            "`source(\"X1/VDD\")` names no source: `/` reaches inside a part, and what stands \
             here is of the scope that the file describes"
                .to_string()
        )
    );
}

#[test]
fn a_pin_is_refused_with_the_connections_to_write() {
    let wanted = Wanted {
        what: "a wire step",
        kinds: &[Kind::Terminal, Kind::PartPort, Kind::OwnPort],
        reach: Reach::Local,
    };
    assert_eq!(
        wanted.refusal(Given::Pin("M1.g")),
        "a wire step takes a terminal, a port of a part or a port of the block, and a pin is \
         none: a device has terminals and a block has ports, so write `term(\"M1.g\")` or \
         `port(\"M1.g\")`"
    );
    // Where no connection belongs, none is spoken of.
    let wanted = Wanted {
        what: "`cell`'s `child`",
        kinds: &[Kind::Part],
        reach: Reach::Local,
    };
    assert_eq!(
        wanted.refusal(Given::Pin("X1.y")),
        "`cell`'s `child` takes a part, and a pin is none: write `part(\"M1\")`"
    );
}

#[test]
fn a_pin_of_a_name_alone_is_refused_with_the_connections_that_it_may_mean() {
    assert_eq!(
        pin_of_name("M1.g"),
        "`pin` takes a port, `pin(port(\"M1.g\"))`, and is its metal: for the connection itself \
         write `term(\"M1.g\")` of a device or `port(\"M1.g\")` of a block"
    );
    // A name of no connection's form gives an example of each.
    assert_eq!(
        pin_of_name("vss"),
        "`pin` takes a port, `pin(port(\"X1.y\"))`, and is its metal: for the connection itself \
         write `term(\"M1.d\")` of a device or `port(\"X1.y\")` of a block"
    );
}

#[test]
fn a_connection_is_a_terminal_of_a_device_and_a_port_of_a_block() {
    assert_eq!(Kind::Terminal.mistaken("M1.g", "M1", false), None);
    assert_eq!(Kind::PartPort.mistaken("X1.y", "X1", true), None);
    assert_eq!(
        Kind::Terminal.mistaken("X1.y", "X1", true).as_deref(),
        Some(
            "`term(\"X1.y\")`: X1 is a block, whose connections are ports: write \
             `port(\"X1.y\")`"
        )
    );
    assert_eq!(
        Kind::PartPort.mistaken("M1.g", "M1", false).as_deref(),
        Some(
            "`port(\"M1.g\")`: M1 is a device, whose connections are terminals: write \
             `term(\"M1.g\")`"
        )
    );
    // Another kind is no connection to mistake.
    assert_eq!(Kind::Net.mistaken("M1.g", "M1", true), None);
}

#[test]
fn the_nearest_name_is_within_two_edits() {
    let ports = ["clk", "inn", "inp", "vdd", "y"];
    assert_eq!(nearest("ipn", ports), Some("inn"));
    assert_eq!(nearest("inpp", ports), Some("inp"));
    assert_eq!(nearest("tail", ports), None);
    assert_eq!(nearest("inp", ["inp"]), None);
}

#[test]
fn edits_count_single_characters() {
    assert_eq!(edits("top", "top"), 0);
    assert_eq!(edits("tpo", "top"), 2);
    assert_eq!(edits("vs", "vss"), 1);
    assert_eq!(edits("", "ab"), 2);
    assert_eq!(edits("µa", "a"), 1);
}
