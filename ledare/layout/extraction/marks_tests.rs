// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An extracted netlist's naming problem as its readers find it, of
//! extracted_marks_test.py's and symmetry_readings_test.py's cases.

use super::*;

/// Replaces extracted_marks_test.py's
/// `test_naming_problem_keeps_all_its_lines`: every line of the problem,
/// in order, without its mark, whatever marks lie between; a mark on the
/// first line is the GDS's line's place, not the problem's.
#[test]
fn a_naming_problem_keeps_all_its_lines() {
    assert_eq!(
        naming_error(
            "* ledare: extracted from the GDS with sha256 123\n\
             * ledare: not named as the schematic: net a is missing\n\
             * ledare: device X4 at -9820 17420\n\
             * ledare: not named as the schematic: net b is missing\n\
             .subckt cell a b\n"
        ),
        Some("net a is missing\nnet b is missing".to_string())
    );
    assert_eq!(
        naming_error(
            "* ledare: not named as the schematic: on the first line\r\n\
             * ledare: not named as the schematic: after a CRLF\r\n\
             * ledare: not named as the schematic: \n"
        ),
        Some("after a CRLF\n".to_string())
    );
}

/// Replaces extracted_marks_test.py's `test_unmarked_netlists`, of the
/// naming problem: none where no line after the first is marked.
#[test]
fn an_unmarked_netlist_has_no_naming_problem() {
    for spice in [
        "",
        ".subckt cell a y\nR0 a y 1k\n.ends\n",
        "* ledare: not named as the schematic: net a is missing\n.subckt cell a\n",
        "* ledare: extracted\n  * ledare: not named as the schematic: indented\n",
    ] {
        assert_eq!(naming_error(spice), None, "{spice:?}");
        assert_eq!(naming_problem(spice), None, "{spice:?}");
    }
}

/// Replaces symmetry_readings_test.py's `NamingErrorTest`'s words: the
/// readings' refusal of a netlist not named as the schematic.
#[test]
fn a_naming_problem_in_the_symmetry_readings_words() {
    assert_eq!(
        naming_problem(
            "* ledare: extracted from the GDS with sha256 123\n\
             * ledare: not named as the schematic: net a is missing\n\
             .subckt dut a b\n.ends\n"
        ),
        Some(
            "The extracted netlist doesn't name its nets as the schematic does: \
             net a is missing"
                .to_string()
        )
    );
}
