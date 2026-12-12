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
fn a_net_named_by_its_first_pin_is_taken() {
    assert_eq!(dotted_net_problem("M1.d", M1_D), None);
    assert_eq!(dotted_net_problem("XC.outn", [("XC", "outn")]), None);
}

#[test]
fn a_net_named_by_another_pin_on_it_is_refused() {
    assert_eq!(
        dotted_net_problem("M3.s", M1_D).as_deref(),
        Some("net `M3.s` uses pin-name form, but its alphabetically first pin is `M1.d`")
    );
}

#[test]
fn a_net_named_by_a_pin_that_isnt_on_it_is_refused() {
    assert_eq!(
        dotted_net_problem("a.b", M1_D).as_deref(),
        Some(
            "net `a.b` uses pin-name form, but that pin is not on the net (its alphabetically \
             first pin is `M1.d`)"
        )
    );
    assert_eq!(
        dotted_net_problem("a.b", []).as_deref(),
        Some("net `a.b` uses pin-name form, but that pin is not on the net")
    );
}

#[test]
fn a_dotted_net_of_no_pins_form_is_refused() {
    for net in ["a.b.c", "bus[0].tap", "a.b[1]", "M1.", "M1..d"] {
        assert_eq!(
            dotted_net_problem(net, M1_D),
            Some(format!(
                "net `{net}` has a dot, which a net's name has only as a pin's: a part, `.` and \
                 a pin of it that is on the net and is the first of the net's pins in \
                 alphabetical order, `M1.d`"
            )),
            "{net}"
        );
    }
}

#[test]
fn a_pin_asked_for_as_a_net_is_found_on_its_net() {
    let pins = [
        ("M1", "d", "M1.d"),
        ("M3", "s", "M1.d"),
        ("M3", "g", "outp"),
        ("X1", "out", "vout"),
    ];
    assert_eq!(pin_on_net("M3.s", pins), Some("M1.d"));
    assert_eq!(pin_on_net("X1.out", pins), Some("vout"));
    assert_eq!(pin_on_net("M3.d", pins), None);
    assert_eq!(pin_on_net("mid", pins), None);
    assert_eq!(pin_on_net("a.b.c", pins), None);
    assert_eq!(on_the_net("M1.d"), "is on the net `M1.d`; write `M1.d`");
}
