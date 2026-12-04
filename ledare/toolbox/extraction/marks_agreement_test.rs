// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The marks that the extraction writes of its message's fields, by the
//! card writer (ledare/circuit/extraction_cards.rs's `marks`), are those of
//! the crate ledare/layout/extraction (marks.rs), whose readers the symmetry
//! check reads a netlist's naming problem by, while the crate stays there
//! unedited (proposals/pdk_packages.md, step 3): the same prefixes and
//! lines, and a problem that the card writer writes read back whole.

use extraction::marks as crate_marks;
use extraction_cards::marks;

#[test]
fn the_card_writer_s_marks_are_the_crate_s() {
    assert_eq!(marks::EXTRACTED_FROM, crate_marks::EXTRACTED_FROM);
    assert_eq!(marks::UNNAMED, crate_marks::UNNAMED);
    assert_eq!(marks::DEVICE, crate_marks::DEVICE);
    assert_eq!(marks::ESTIMATED_SQUARES, crate_marks::ESTIMATED_SQUARES);
    assert_eq!(marks::OWN_FILL, crate_marks::OWN_FILL);
    assert_eq!(
        marks::extracted_from_line("ab12"),
        crate_marks::extracted_from_line("ab12")
    );
    assert_eq!(
        marks::device_line("X4", -9820, 17420),
        crate_marks::device_line("X4", -9820, 17420)
    );
    assert_eq!(
        marks::estimated_squares_line(2, 3, 0.0602106),
        crate_marks::estimated_squares_line(2, 3, 0.0602106)
    );
    assert_eq!(marks::own_fill_line(5, 1), crate_marks::own_fill_line(5, 1));
    let problem = "net a is missing\r\nnet b is missing\n";
    assert_eq!(
        marks::unnamed_lines(problem),
        crate_marks::unnamed_lines(problem)
    );
}

#[test]
fn a_problem_that_the_card_writer_writes_is_read_back_by_the_crate() {
    let text = format!(
        "{}{}{}.subckt cell a b\n.ends\n",
        marks::extracted_from_line("ab12"),
        marks::unnamed_lines("net a is missing\nnet b is missing"),
        marks::device_line("X0", 1, 2)
    );
    assert_eq!(
        crate_marks::naming_error(&text),
        Some("net a is missing\nnet b is missing".to_string())
    );
}
