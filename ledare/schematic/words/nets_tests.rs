// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// The StrongARM's net `M1.d` (blocks/strongarm/strongarm.schi).
const M1_D: [(&str, &str); 5] = [
    ("M3", "s"),
    ("M1", "d"),
    ("MD9", "d"),
    ("M9", "d"),
    ("MD9", "s"),
];

#[test]
fn a_net_of_no_dot_is_the_forms_alone() {
    assert_eq!(dotted_net_problem("mid", M1_D), None);
    assert_eq!(dotted_net_problem("d[3]", M1_D), None);
}

#[test]
fn a_net_named_by_its_first_connection_is_taken() {
    assert_eq!(dotted_net_problem("M1.d", M1_D), None);
    assert_eq!(dotted_net_problem("XC.outn", [("XC", "outn")]), None);
}

#[test]
fn a_net_named_by_another_connection_on_it_is_refused() {
    assert_eq!(
        dotted_net_problem("M3.s", M1_D).as_deref(),
        Some(
            "net `M3.s` has a connection's name, but its alphabetically first connection is `M1.d`"
        )
    );
}

#[test]
fn a_net_named_by_a_connection_that_isnt_on_it_is_refused() {
    assert_eq!(
        dotted_net_problem("a.b", M1_D).as_deref(),
        Some(
            "net `a.b` has a connection's name, but that connection is not on the net (its alphabetically \
             first connection is `M1.d`)"
        )
    );
    assert_eq!(
        dotted_net_problem("a.b", []).as_deref(),
        Some("net `a.b` has a connection's name, but that connection is not on the net")
    );
}

#[test]
fn a_dotted_net_of_no_connections_form_is_refused() {
    for net in ["a.b.c", "bus[0].tap", "a.b[1]", "M1.", "M1..d"] {
        assert_eq!(
            dotted_net_problem(net, M1_D),
            Some(format!(
                "net `{net}` has a dot, which a net's name has only as a connection's: a part, `.` and \
                 a connection of it that is on the net and is the first of the net's connections in \
                 alphabetical order, `M1.d`"
            )),
            "{net}"
        );
    }
}

#[test]
fn a_connection_asked_for_as_a_net_is_found_on_its_net() {
    let connections = [
        ("M1", "d", "M1.d"),
        ("M3", "s", "M1.d"),
        ("M3", "g", "outp"),
        ("X1", "out", "vout"),
    ];
    assert_eq!(connection_on_net("M3.s", connections), Some("M1.d"));
    assert_eq!(connection_on_net("X1.out", connections), Some("vout"));
    assert_eq!(connection_on_net("M3.d", connections), None);
    assert_eq!(connection_on_net("mid", connections), None);
    assert_eq!(connection_on_net("a.b.c", connections), None);
    assert_eq!(on_the_net("M1.d"), "is on the net `M1.d`; write `M1.d`");
}
