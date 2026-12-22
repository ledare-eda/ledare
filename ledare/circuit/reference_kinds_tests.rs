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
        assert_eq!(Kind::named(kind.word()), Some(kind));
    }
    assert_eq!(Kind::named("site"), None);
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
        (Kind::Pin, "M1.d", Local),
        (Kind::Pin, "DUT/X1.out", Inside),
        (Kind::Part, "M1", Local),
        (Kind::Part, "X3/X1/M1", Inside),
        (Kind::Port, "inp", Local),
        (Kind::Port, "M1.d", Local),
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
            "`net(\"a.b.c\")` names no net: it has a dot only where a pin names it, `M1.d`",
        ),
        (
            Kind::Port,
            "clk b",
            Local,
            "`port(\"clk b\")` names no port: a name is a letter or `_`, then letters, digits \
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
            Kind::Pin,
            "M1",
            Local,
            "`pin(\"M1\")` names no pin: a pin is its part, a dot and its name, `M1.d`",
        ),
        (
            Kind::Pin,
            "3a/M1.d",
            Inside,
            "`pin(\"3a/M1.d\")` names no pin: '3a' is no instance's name",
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
        kinds: &[Kind::Net, Kind::Pin],
        reach: Reach::Inside,
    };
    assert_eq!(
        wanted.refusal(Given::Str("DUT/M1.d")),
        "a probe takes a net or a pin, not a string: write `net(\"DUT/M1.d\")` or \
         `pin(\"DUT/M1.d\")`"
    );
    // No pin has the name `tail`.
    assert_eq!(
        wanted.refusal(Given::Str("tail")),
        "a probe takes a net or a pin, not a string: write `net(\"tail\")`"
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
