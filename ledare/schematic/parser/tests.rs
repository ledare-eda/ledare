//! Tests ported from retone's dsp/circuit/ascii_schematic/circuit_builder_test.cc,
//! plus tests of what this parser adds: net names, unconnected pins and error
//! positions.

use super::*;

fn pin_names(entries: &[(&str, &[&str])]) -> PinNames {
    entries
        .iter()
        .map(|(element, pins)| {
            (
                element.to_string(),
                pins.iter().map(|pin| pin.to_string()).collect(),
            )
        })
        .collect()
}

fn build_with(drawing: &str, names: &PinNames) -> Connectivity {
    match parse(drawing, names) {
        Ok(connectivity) => connectivity,
        Err(error) => panic!(
            r"
unexpected parse error: {error}
{drawing}"
        ),
    }
}

fn build(drawing: &str) -> Connectivity {
    build_with(drawing, &PinNames::new())
}

fn error_with(drawing: &str, names: &PinNames) -> ParseError {
    match parse(drawing, names) {
        Ok(connectivity) => panic!(
            r"
expected a parse error, got {connectivity:?}
{drawing}"
        ),
        Err(error) => error,
    }
}

fn error(drawing: &str) -> ParseError {
    error_with(drawing, &PinNames::new())
}

fn assert_error(drawing: &str, expected: &str) {
    let error = error(drawing);
    assert!(
        error.message.contains(expected),
        "expected an error containing {expected:?}, got {error}"
    );
}

fn assert_error_with(drawing: &str, names: &PinNames, expected: &str) {
    let error = error_with(drawing, names);
    assert!(
        error.message.contains(expected),
        "expected an error containing {expected:?}, got {error}"
    );
}

fn element<'a>(connectivity: &'a Connectivity, name: &str) -> &'a Element {
    connectivity
        .elements
        .iter()
        .find(|element| element.name == name)
        .unwrap_or_else(|| panic!("no element {name} in {connectivity:?}"))
}

/// The nets of an element's pins, in pin order.
fn nets(connectivity: &Connectivity, name: &str) -> Vec<Option<String>> {
    element(connectivity, name)
        .pins
        .iter()
        .map(|pin| pin.net.clone())
        .collect()
}

fn connected(connectivity: &Connectivity, a: &str, b: &str) -> bool {
    let a_nets = nets(connectivity, a);
    nets(connectivity, b)
        .iter()
        .any(|net| net.is_some() && a_nets.contains(net))
}

fn net(name: &str) -> Option<String> {
    Some(name.to_string())
}

mod example {
    use super::*;

    #[test]
    fn almost_rlc_circuit() {
        // Some wires are removed to make the assertions more meaningful.
        // (Otherwise all elements are connected to all elements.)
        let circuit = build(
            r"

            *--L--*
            |     |
        *---*     *----*----*
        |         |         |
        |      C--*         |
        |                   |
        IN            OUT   RL
        |              |    |
        |              |    |
        |              |    |
        *--------------*----*

    ",
        );
        assert!(connected(&circuit, "IN", "OUT"));
        assert!(connected(&circuit, "IN", "RL"));
        assert!(connected(&circuit, "IN", "L"));
        assert!(!connected(&circuit, "IN", "C"));
        assert!(connected(&circuit, "OUT", "RL"));
        assert!(!connected(&circuit, "OUT", "L"));
        assert!(!connected(&circuit, "OUT", "C"));
        assert!(connected(&circuit, "C", "L"));
    }
}

mod element_names {
    use super::*;

    #[test]
    fn empty_drawing_has_no_elements() {
        assert!(build("").elements.is_empty());
    }

    #[test]
    fn elements_are_found() {
        let circuit = build(
            r"
        NEWNAME
      ",
        );
        assert_eq!(element(&circuit, "NEWNAME").pins, vec![]);
    }

    #[test]
    fn elements_cannot_appear_twice() {
        assert_error(
            r"
        CP CP
      ",
            "element CP appears more than once",
        );
    }

    #[test]
    fn elements_are_not_connected_without_wires() {
        let circuit = build(
            r"
        CP VP
      ",
        );
        assert!(!connected(&circuit, "CP", "VP"));
    }

    #[test]
    fn digits_before_a_name_are_not_part_of_it() {
        let circuit = build("1R");
        assert_eq!(circuit.elements.len(), 1);
        assert_eq!(circuit.elements[0].name, "R");
    }

    #[test]
    fn elements_are_sorted_by_name() {
        let circuit = build("Z-A-M");
        let names: Vec<&str> = circuit.elements.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["A", "M", "Z"]);
    }
}

mod named_nets {
    use super::*;

    fn assert_resistor_on(drawing: &str, name: &str) {
        let circuit = build(drawing);
        assert_eq!(circuit.labeled_nets, vec![name.to_string()]);
        assert_eq!(nets(&circuit, "R"), vec![net(name)]);
    }

    #[test]
    fn lower_case_letter() {
        assert_resistor_on(
            r"
        R---[Gnd]
      ",
            "Gnd",
        );
    }

    #[test]
    fn number() {
        assert_resistor_on(
            r"
        R---[G1]
      ",
            "G1",
        );
    }

    #[test]
    fn wire_to_the_left() {
        assert_resistor_on(
            r"
        R---[GND]
      ",
            "GND",
        );
    }

    #[test]
    fn wire_to_the_right() {
        assert_resistor_on(
            r"
        [GND]---R
      ",
            "GND",
        );
    }

    #[test]
    fn wire_from_the_top() {
        assert_resistor_on(
            r"
          R
          |
        [GND]
      ",
            "GND",
        );
    }

    #[test]
    fn wire_from_the_bottom() {
        assert_resistor_on(
            r"
        [GND]
          |
          R
      ",
            "GND",
        );
    }

    #[test]
    fn same_label_connects_elements() {
        let circuit = build(
            r"
        [GND]    [GND]
          |        |
          R        C
      ",
        );
        assert!(connected(&circuit, "R", "C"));
    }

    #[test]
    fn different_labels_do_not_connect_elements() {
        let circuit = build(
            r"
        [GND]    [VDD]
          |        |
          R        C
      ",
        );
        assert!(!connected(&circuit, "R", "C"));
    }

    #[test]
    fn nets_with_different_names_cannot_be_connected() {
        assert_error(
            r"
        [GND]---[VDD]
      ",
            "net has multiple names: GND and VDD",
        );
    }

    #[test]
    fn net_can_be_connected_to_itself() {
        build(
            r"
        [GND]---[GND]
      ",
        );
    }

    #[test]
    fn label_cannot_end_the_drawing() {
        error("[");
    }

    #[test]
    fn name_cannot_be_empty() {
        assert_error("[]", "empty name");
    }

    #[test]
    fn label_cannot_contain_horizontal_wire() {
        error(
            r"
        [GND-VDD]
      ",
        );
    }

    #[test]
    fn label_cannot_contain_vertical_wire() {
        error(
            r"
           R
           |
        [GN|D]
           |
           C
      ",
        );
    }

    #[test]
    fn label_cannot_contain_whitespace() {
        error(
            r"
        [GN D]
      ",
        );
    }

    #[test]
    fn unterminated_label_fails() {
        error(
            r"
        [GND
      ",
        );
    }

    #[test]
    fn lone_closing_bracket_fails() {
        error(
            r"
        ]
      ",
        );
    }

    #[test]
    fn lone_opening_bracket_fails() {
        error(
            r"
        [
      ",
        );
    }

    #[test]
    fn label_without_opening_bracket_fails() {
        error(
            r"
        GND]
      ",
        );
    }

    #[test]
    fn label_must_end_on_the_same_line() {
        error(
            r"
        [GND
        ]
      ",
        );
    }
}

mod wires {
    use super::*;

    fn assert_connected(drawing: &str) {
        assert!(
            connected(&build(drawing), "CP", "VP"),
            r"
not connected:
{drawing}"
        );
    }

    fn assert_not_connected(drawing: &str) {
        assert!(
            !connected(&build(drawing), "CP", "VP"),
            r"
connected:
{drawing}"
        );
    }

    mod horizontal {
        use super::*;

        #[test]
        fn interrupted_wire_does_not_connect() {
            assert_not_connected(
                r"
          CP- -VP
        ",
            );
        }

        #[test]
        fn short_wire_connects() {
            assert_connected(
                r"
          CP-VP
        ",
            );
        }

        #[test]
        fn long_wire_connects() {
            assert_connected(
                r"
          CP---VP
        ",
            );
        }

        #[test]
        fn independent_wires_connect_independently() {
            let circuit = build(
                r"
          CP---VP
          CP2--VP2
        ",
            );
            assert!(connected(&circuit, "CP", "VP"));
            assert!(connected(&circuit, "CP2", "VP2"));
            assert!(!connected(&circuit, "CP", "CP2"));
            assert!(!connected(&circuit, "CP", "VP2"));
            assert!(!connected(&circuit, "VP", "VP2"));
            assert!(!connected(&circuit, "VP", "CP2"));
        }

        #[test]
        fn wire_passing_by_does_not_connect() {
            assert_not_connected(
                r"
          CP------
              VP
        ",
            );
        }
    }

    mod vertical {
        use super::*;

        #[test]
        fn left() {
            assert_connected(
                r"
          CP
          |
          VP
        ",
            );
        }

        #[test]
        fn right() {
            assert_connected(
                r"
          CP
           |
          VP
        ",
            );
        }

        #[test]
        fn beyond_left_does_not_connect() {
            assert_not_connected(
                r"
          CP
          |
           VP
        ",
            );
        }

        #[test]
        fn beyond_right_does_not_connect() {
            assert_not_connected(
                r"
          CP
           |
        VP
        ",
            );
        }

        #[test]
        fn passing_by_does_not_connect() {
            assert_not_connected(
                r"
          CP
          |
          |VP
        ",
            );
        }
    }

    mod diagonal {
        use super::*;

        #[test]
        fn left_corner() {
            assert_connected(
                r"
          CP
            \
             VP
        ",
            );
        }

        #[test]
        fn beyond_top_left_corner_does_not_connect() {
            assert_not_connected(
                r"
          CP
            \
              VP
        ",
            );
        }

        #[test]
        fn beyond_bottom_right_corner_does_not_connect() {
            assert_not_connected(
                r"
          CP
             \
              VP
        ",
            );
        }

        #[test]
        fn right_corner() {
            assert_connected(
                r"
             CP
            /
          VP
        ",
            );
        }

        #[test]
        fn beyond_top_right_corner_does_not_connect() {
            assert_not_connected(
                r"
              CP
             /
          VP
        ",
            );
        }

        #[test]
        fn beyond_bottom_left_corner_does_not_connect() {
            assert_not_connected(
                r"
              CP
            /
          VP
        ",
            );
        }

        #[test]
        fn middle_left() {
            assert_connected(
                r"
          CP
           \
           VP
        ",
            );
        }

        #[test]
        fn middle_right() {
            assert_connected(
                r"
           CP
           / 
          VP
        ",
            );
        }

        #[test]
        fn forward_wire_passing_by_on_the_left_does_not_connect() {
            assert_not_connected(
                r"
                /
               /CP
              /
            VP
          ",
            );
        }

        #[test]
        fn forward_wire_passing_by_on_the_right_does_not_connect() {
            assert_not_connected(
                r"
                /
             CP/
              /
            VP
          ",
            );
        }

        #[test]
        fn backward_wire_passing_by_on_the_right_does_not_connect() {
            assert_not_connected(
                r"
            CP
              \
             VP\
                \
          ",
            );
        }

        #[test]
        fn backward_wire_passing_by_on_the_left_does_not_connect() {
            assert_not_connected(
                r"
            CP
              \
               \VP
                \
          ",
            );
        }
    }

    mod stars {
        use super::*;

        #[test]
        fn horizontally() {
            assert_connected(
                r"
          CP-*-VP
        ",
            );
        }

        #[test]
        fn connects_only_once() {
            let circuit = build(
                r"
          CP-*
             VP
        ",
            );
            assert!(connected(&circuit, "CP", "VP"));
            assert_eq!(nets(&circuit, "CP").len(), 1);
            assert_eq!(nets(&circuit, "VP").len(), 1);
            assert_eq!(nets(&circuit, "CP"), nets(&circuit, "VP"));
        }

        #[test]
        fn vertically() {
            assert_connected(
                r"
          CP
          |
          *
          |
          VP
        ",
            );
        }

        #[test]
        fn diagonally_forward() {
            assert_connected(
                r"
          CP
            \
             *
              \
               VP
        ",
            );
        }

        #[test]
        fn diagonally_backward() {
            assert_connected(
                r"
               CP
              /
             *
            /
          VP
        ",
            );
        }

        #[test]
        fn directly_at_element() {
            assert_connected(
                r"
          VP-*CP
        ",
            );
        }

        #[test]
        fn stars_connect_to_each_other() {
            assert_connected(
                r"
          VP-**-CP
        ",
            );
        }

        #[test]
        fn star_chain_makes_a_wire() {
            assert_connected(
                r"
          VP**   CP
              *    *
             *  ****
              **
        ",
            );
        }

        #[test]
        fn star_block_makes_a_wire() {
            assert_connected(
                r"
          VP******
            ******
            ******CP
        ",
            );
        }
    }

    mod pluses {
        use super::*;

        #[test]
        fn horizontal_wire_connects() {
            assert_connected(
                r"
          CP-+-VP
        ",
            );
        }

        #[test]
        fn vertical_wire_connects() {
            assert_connected(
                r"
          CP
          |
          +
          |
          VP
        ",
            );
        }

        #[test]
        fn right_angles_do_not_connect() {
            assert_not_connected(
                r"
            CP
            |
            +-VP
          ",
            );
            assert_not_connected(
                r"
               CP
               |
            VP-+
          ",
            );
            assert_not_connected(
                r"
            +-VP
            |
            CP
          ",
            );
            assert_not_connected(
                r"
            VP-+
               |
               CP
          ",
            );
        }

        #[test]
        fn diagonal_angles_do_not_connect() {
            assert_not_connected(
                r"
                  CP
                 /
            VP--+
          ",
            );
            assert_not_connected(
                r"
            CP
              \
               +--VP
          ",
            );
            assert_not_connected(
                r"
            VP--+
                 \
                  CP
          ",
            );
            assert_not_connected(
                r"
               +--VP
              /
            CP
          ",
            );
        }
    }

    mod crossings {
        use super::*;

        #[test]
        fn forward_wire_connects() {
            assert_connected(
                r"
               CP
              /
             x
            /
          VP
        ",
            );
        }

        #[test]
        fn backward_wire_connects() {
            assert_connected(
                r"
          CP
            \
             x
              \
               VP
        ",
            );
        }

        #[test]
        fn right_angles_between_diagonals_do_not_connect() {
            assert_not_connected(
                r"
            CP   VP
              \ /
               x
          ",
            );
            assert_not_connected(
                r"
               x
              / \
            CP   VP
          ",
            );
            assert_not_connected(
                r"
            VP
              \
               x
              /
            CP
          ",
            );
            assert_not_connected(
                r"
              VP
             /
            x
             \
              CP
          ",
            );
        }

        #[test]
        fn straight_wires_do_not_connect() {
            assert_not_connected(
                r"
               CP
               |
               x
              /
            VP
          ",
            );
            assert_not_connected(
                r"
            CP-x
              /
            VP
          ",
            );
            assert_not_connected(
                r"
               x-CP
              /
            VP
          ",
            );
            assert_not_connected(
                r"
            VP
              \
               x
               |
               CP
          ",
            );
        }
    }
}

mod single_letter_pin_labels {
    use super::*;

    #[test]
    fn label_a_at_start_of_name() {
        let circuit = build(
            r"
          CP--aVP
        ",
        );
        assert!(connected(&circuit, "CP", "VP"));
        assert_eq!(nets(&circuit, "CP").len(), 1);
        assert_eq!(nets(&circuit, "VP"), nets(&circuit, "CP"));
    }

    #[test]
    fn label_b_at_start_of_name() {
        let circuit = build(
            r"
          CP--bVP
        ",
        );
        assert!(connected(&circuit, "CP", "VP"));
        let vp = nets(&circuit, "VP");
        assert_eq!(vp.len(), 2);
        assert_eq!(vp[0], None);
        assert_eq!(vp[1], nets(&circuit, "CP")[0]);
    }

    #[test]
    fn label_a_at_end_of_name() {
        let circuit = build(
            r"
          VPa--CP
        ",
        );
        assert_eq!(nets(&circuit, "VP"), nets(&circuit, "CP"));
    }

    #[test]
    fn label_b_at_end_of_name() {
        let circuit = build(
            r"
          VPb--CP
        ",
        );
        let vp = nets(&circuit, "VP");
        assert_eq!(vp.len(), 2);
        assert_eq!(vp[0], None);
        assert_eq!(vp[1], nets(&circuit, "CP")[0]);
    }

    fn assert_two_pins(drawing: &str) {
        let circuit = build(drawing);
        let vp = nets(&circuit, "VP");
        assert_eq!(vp.len(), 2);
        assert_ne!(vp[0], vp[1]);
        assert_eq!(vp[0], nets(&circuit, "CP")[0]);
        assert_eq!(vp[1], nets(&circuit, "CP2")[0]);
    }

    #[test]
    fn two_pin_labels() {
        assert_two_pins(
            r"
              a--CP
            VP
              b--CP2
          ",
        );
    }

    #[test]
    fn just_the_first_pin_labeled() {
        assert_two_pins(
            r"
              a--CP
            VP
              *--CP2
          ",
        );
    }

    #[test]
    fn just_the_second_pin_labeled() {
        assert_two_pins(
            r"
              *--CP
            VP
              b--CP2
          ",
        );
    }

    #[test]
    fn label_above_the_name() {
        assert!(connected(
            &build(
                r"
          CP--a
              VP
        "
            ),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn label_below_the_name() {
        assert!(connected(
            &build(
                r"
              VP
          CP--a
        "
            ),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn label_at_start_of_line() {
        assert!(connected(
            &build(
                r"
aVP
|
CP"
            ),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn label_cannot_be_used_by_two_elements() {
        assert_error(
            r"
          VP
          a
          CP
        ",
            "is used by multiple elements",
        );
    }

    #[test]
    fn labels_have_one_letter() {
        assert_error(
            r"
          VP
          ab
        ",
            "must have one letter",
        );
    }

    #[test]
    fn lower_case_name_is_an_unused_pin_label() {
        assert_error(
            r"
          elm
        ",
            "pin label 'elm' is not next to an element",
        );
    }

    #[test]
    fn a_pin_beside_a_name_is_lower_case_letters() {
        // A digit after a pin's label beside an element's name, which a
        // pin list's bracketed label takes, is part of the element's name.
        assert_error(
            r"
          MPd1
        ",
            "element name 'MPd1' contains lower case letters",
        );
    }

    #[test]
    fn element_names_must_not_contain_lower_case() {
        assert_error(
            r"
          ElM
        ",
            "contains lower case letters",
        );
    }
}

mod multi_letter_pin_labels {
    use super::*;

    fn names() -> PinNames {
        pin_names(&[("VP", &["pos", "neg"]), ("CP", &["p", "n"])])
    }

    #[test]
    fn label_pos_at_start_of_name() {
        let circuit = build_with(
            r"
          CP--posVP
        ",
            &names(),
        );
        assert_eq!(nets(&circuit, "VP")[0], nets(&circuit, "CP")[0]);
        assert!(nets(&circuit, "VP")[0].is_some());
    }

    #[test]
    fn label_neg_at_start_of_name() {
        let circuit = build_with(
            r"
          CP--negVP
        ",
            &names(),
        );
        let vp = nets(&circuit, "VP");
        assert_eq!(vp[0], None);
        assert_eq!(vp[1], nets(&circuit, "CP")[0]);
    }

    #[test]
    fn label_pos_at_end_of_name() {
        let circuit = build_with(
            r"
          VPpos--CP
        ",
            &names(),
        );
        assert_eq!(nets(&circuit, "VP")[0], nets(&circuit, "CP")[0]);
    }

    #[test]
    fn label_neg_at_end_of_name() {
        let circuit = build_with(
            r"
          VPneg--CP
        ",
            &names(),
        );
        let vp = nets(&circuit, "VP");
        assert_eq!(vp[0], None);
        assert_eq!(vp[1], nets(&circuit, "CP")[0]);
    }

    #[test]
    fn single_letter_labels_from_names() {
        let circuit = build_with(
            r"
          R1-pCPn--R2
        ",
            &names(),
        );
        let cp = nets(&circuit, "CP");
        assert_eq!(cp.len(), 2);
        assert_ne!(nets(&circuit, "R1"), nets(&circuit, "R2"));
        assert_eq!(cp[0], nets(&circuit, "R1")[0]);
        assert_eq!(cp[1], nets(&circuit, "R2")[0]);
    }

    fn assert_two_pins(drawing: &str) {
        let circuit = build_with(drawing, &names());
        let vp = nets(&circuit, "VP");
        assert_eq!(vp.len(), 2);
        assert_ne!(vp[0], vp[1]);
        assert_eq!(vp[0], nets(&circuit, "CP")[0]);
        assert_eq!(vp[1], nets(&circuit, "CP2")[0]);
    }

    #[test]
    fn two_pin_labels() {
        assert_two_pins(
            r"
              pos--CP
            VP
              neg--CP2
          ",
        );
    }

    #[test]
    fn just_the_first_pin_labeled() {
        assert_two_pins(
            r"
              pos--CP
            VP
              *--CP2
          ",
        );
    }

    #[test]
    fn just_the_second_pin_labeled() {
        assert_two_pins(
            r"
              *--CP
            VP
              neg--CP2
          ",
        );
    }

    #[test]
    fn label_above_the_name() {
        let circuit = build_with(
            r"
          CP--pos
              VP
        ",
            &names(),
        );
        assert!(connected(&circuit, "CP", "VP"));
    }

    #[test]
    fn label_below_the_name() {
        let circuit = build_with(
            r"
              VP
          CP--pos
        ",
            &names(),
        );
        assert!(connected(&circuit, "CP", "VP"));
    }

    #[test]
    fn label_at_start_of_line() {
        assert!(connected(
            &build_with(
                r"
posVP
|
CP",
                &names()
            ),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn label_cannot_be_used_by_two_elements() {
        assert_error_with(
            r"
          VP
          pos
          CP
        ",
            &names(),
            "is used by multiple elements",
        );
    }

    #[test]
    fn undeclared_elements_are_fine() {
        assert!(connected(&build_with("R1-R2", &names()), "R1", "R2"));
    }

    #[test]
    fn undeclared_pin_label_is_an_error() {
        assert_error_with(
            r"
          VPhej
        ",
            &names(),
            "element VP has no pin 'hej'",
        );
    }
}

mod pin_lists {
    use super::*;

    fn names() -> PinNames {
        pin_names(&[("VP", &["pos", "neg"]), ("CP", &["p", "n"])])
    }

    #[test]
    fn empty_pin_list_does_nothing() {
        assert!(connected(
            &build_with(
                r"
          CP-VP()
        ",
                &names()
            ),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn closing_parenthesis_does_not_connect() {
        assert!(!connected(
            &build_with(
                r"
          CP()-VP
        ",
                &names()
            ),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn opening_parenthesis_at_end_of_line() {
        assert_error_with("VP(", &names(), "opening parenthesis at the end of a line");
    }

    #[test]
    fn lone_closing_parenthesis() {
        assert_error_with(
            r"
          R1)
        ",
            &names(),
            "unmatched closing parenthesis",
        );
    }

    #[test]
    fn unterminated_pin_list() {
        assert_error_with(
            r"
          VP(pos
        ",
            &names(),
            "unmatched opening parenthesis",
        );
    }

    #[test]
    fn nested_parentheses() {
        assert_error_with(
            r"
          VP(pos())
        ",
            &names(),
            "nested parenthesis",
        );
    }

    #[test]
    fn comma_in_pin_list() {
        assert_error_with(
            r"
          VP(pos, neg)
        ",
            &names(),
            "unexpected character",
        );
    }

    #[test]
    fn wire_through_pin_list() {
        assert_error_with(
            r"
                 R1
                 |
          VP(pos | neg)
                 |
                 R2
        ",
            &names(),
            "unexpected character",
        );
    }

    #[test]
    fn free_standing_pin_list() {
        assert_error_with(
            r"
          (label)
        ",
            &names(),
            "is not next to an element",
        );
    }

    #[test]
    fn pin_list_not_directly_after_element() {
        assert_error_with(
            r"
          VP (label)
        ",
            &names(),
            "is not next to an element",
        );
    }

    #[test]
    fn pin_list_below_element() {
        assert_error_with(
            r"
          VP
           (pos)
        ",
            &names(),
            "a pin list must directly follow the element's name",
        );
    }

    #[test]
    fn single_label() {
        let circuit = build_with(
            r"
          VP(pos)
              |
              CP
        ",
            &names(),
        );
        assert_eq!(nets(&circuit, "VP")[0], nets(&circuit, "CP")[0]);
        assert!(nets(&circuit, "CP")[0].is_some());
    }

    #[test]
    fn two_labels() {
        let circuit = build_with(
            r"
          VP(pos   neg)
              |     |
              CP    R1
        ",
            &names(),
        );
        let vp = nets(&circuit, "VP");
        assert_eq!(vp.len(), 2);
        assert_eq!(vp[0], nets(&circuit, "CP")[0]);
        assert_eq!(vp[1], nets(&circuit, "R1")[0]);
        assert_ne!(vp[0], vp[1]);
    }
}

mod additions {
    use super::*;

    const INVERTER: &str = r"
               [vdd]
                |
                s
          *---gMPb---[vdd]
          |     d
   [a]----*     *----[y]
          |     d
          *---gMNb---[vss]
                s
                |
               [vss]
";

    fn mosfet_names() -> PinNames {
        pin_names(&[("MP", &["d", "g", "s", "b"]), ("MN", &["d", "g", "s", "b"])])
    }

    #[test]
    fn inverter() {
        let circuit = build_with(INVERTER, &mosfet_names());
        assert_eq!(
            nets(&circuit, "MP"),
            vec![net("y"), net("a"), net("vdd"), net("vdd")]
        );
        assert_eq!(
            nets(&circuit, "MN"),
            vec![net("y"), net("a"), net("vss"), net("vss")]
        );
        assert_eq!(circuit.labeled_nets, ["a", "vdd", "vss", "y"]);
        let pins: Vec<&str> = element(&circuit, "MP")
            .pins
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(pins, ["d", "g", "s", "b"]);
    }

    #[test]
    fn element_positions_are_one_based() {
        let circuit = build_with(INVERTER, &mosfet_names());
        let mp = element(&circuit, "MP");
        assert_eq!((mp.line, mp.column), (5, 16));
    }

    #[test]
    fn unlabeled_nets_are_named_after_their_first_pin() {
        let circuit = build("R2---R1---C9");
        assert_eq!(nets(&circuit, "R1"), vec![net("R1.a"), net("C9.a")]);
        assert_eq!(nets(&circuit, "R2"), vec![net("R1.a")]);
    }

    #[test]
    fn unconnected_declared_pins_have_no_net() {
        let circuit = build_with("[a]---gMP", &mosfet_names());
        assert_eq!(nets(&circuit, "MP"), vec![None, net("a"), None, None]);
    }

    #[test]
    fn more_connections_than_pins_is_an_error() {
        let names = pin_names(&[("R", &["p", "n"])]);
        assert_error_with(
            r"
  A
  |
B-R-C
",
            &names,
            "element R has 3 connections but only 2 pins",
        );
    }

    #[test]
    fn errors_have_positions() {
        let error = error(
            r"
  R1 ~ R2
",
        );
        assert_eq!((error.line, error.column), (2, 6));
        assert!(error.message.contains("unexpected character '~'"));
    }

    #[test]
    fn tabs_are_errors() {
        assert_error("R1\t-R2", "unexpected character");
    }

    #[test]
    fn non_ascii_is_an_error() {
        let error = error("R1 — R2");
        assert!(error.message.contains("non-ASCII"));
        assert_eq!((error.line, error.column), (1, 4));
    }

    #[test]
    fn letters_touching_vertically_or_diagonally_do_not_connect() {
        let names = pin_names(&[("MP1", &["d", "g", "s", "b"])]);
        // s touches b diagonally.
        let drawing = r"
           [n4]
            |
            s
  [n1]---gMP1b---[n3]
           d
           |
          [n2]
";
        let circuit = build_with(drawing, &names);
        assert_eq!(
            nets(&circuit, "MP1"),
            vec![net("n2"), net("n1"), net("n4"), net("n3")]
        );
    }

    #[test]
    fn letters_touching_vertically_do_not_connect() {
        let names = pin_names(&[("RA", &["p", "n"]), ("RB", &["p", "n"])]);
        // The n of RB is directly above the p of RA. Each label is out of
        // reach of the other element.
        let drawing = r"
RB
 n
 p
RA
";
        let circuit = build_with(drawing, &names);
        assert_eq!(nets(&circuit, "RB"), vec![None, net("RB.n")]);
        assert_eq!(nets(&circuit, "RA"), vec![net("RA.p"), None]);
    }

    #[test]
    fn pin_labels_may_contain_x() {
        let names = pin_names(&[("X1", &["xin", "outx"]), ("X2", &["aux", "b"])]);
        let circuit = build_with(
            r"
[a]---xinX1outx---[b]

[c]-auxX2",
            &names,
        );
        assert_eq!(nets(&circuit, "X1"), vec![net("a"), net("b")]);
        assert_eq!(nets(&circuit, "X2"), vec![net("c"), None]);
    }

    #[test]
    fn pin_list_labels_may_contain_x() {
        let names = pin_names(&[("X1", &["xin", "y"])]);
        let circuit = build_with(
            r"
X1(xin y)
   |   |
  [a] [b]",
            &names,
        );
        assert_eq!(nets(&circuit, "X1"), vec![net("a"), net("b")]);
    }

    /// A two-pin element drawn sideways, labelled at both ends against its
    /// pins' order: a diode's cathode, its second pin, on the left, as
    /// docs/schematic_syntax.md draws it, and its anode on the right.
    #[test]
    fn two_pins_labelled_against_their_order() {
        let circuit = build_with("[g]---cD1a---[vss]", &pin_names(&[("D1", &["a", "c"])]));
        assert_eq!(nets(&circuit, "D1"), vec![net("vss"), net("g")]);
        assert_eq!(circuit.labeled_nets, ["g", "vss"]);
    }

    /// A testbench's drawing: sources sideways between junctions, each
    /// junction wired down to a label, and an instance whose pin list's
    /// pins are wired down to labels, ground's label drawn three times,
    /// which make one net.
    #[test]
    fn sources_between_junctions_and_an_instance_on_labels() {
        let circuit = build_with(
            r"
     *-pVDDn-*       *-pVINn-*
     |       |       |       |
   [vdd]   [gnd]   [in]    [gnd]

   DUT(a   y   vdd   vss)
       |   |    |     |
     [in] [out] [vdd] [gnd]
",
            &pin_names(&[
                ("DUT", &["a", "y", "vdd", "vss"]),
                ("VDD", &["p", "n"]),
                ("VIN", &["p", "n"]),
            ]),
        );
        assert_eq!(
            nets(&circuit, "DUT"),
            vec![net("in"), net("out"), net("vdd"), net("gnd")]
        );
        assert_eq!(nets(&circuit, "VDD"), vec![net("vdd"), net("gnd")]);
        assert_eq!(nets(&circuit, "VIN"), vec![net("in"), net("gnd")]);
        assert_eq!(circuit.labeled_nets, ["gnd", "in", "out", "vdd"]);
    }

    #[test]
    fn pin_list_connects_hierarchical_instance() {
        let names = pin_names(&[("X1", &["a", "y", "vdd", "vss"])]);
        let circuit = build_with(
            r"
     [vdd]  [vss]
       |      |
X1(a y vdd    vss)
   |  \
 [in] [out]
",
            &names,
        );
        assert_eq!(
            nets(&circuit, "X1"),
            vec![net("in"), net("out"), net("vdd"), net("vss")]
        );
    }
}

mod net_labels_in_pin_lists {
    use super::*;

    fn names() -> PinNames {
        pin_names(&[
            ("X1", &["a", "y", "vdd", "vss"]),
            ("X2", &["a", "y", "vdd", "vss"]),
            ("X3", &["top", "b0", "b1", "bd"]),
        ])
    }

    /// Asserts an error containing `expected` at 1-based `line` and `column`.
    fn assert_error_at(drawing: &str, expected: &str, line: usize, column: usize) {
        let error = error_with(drawing, &names());
        assert!(
            error.message.contains(expected),
            "expected an error containing {expected:?}, got {error}"
        );
        assert_eq!((error.line, error.column), (line, column), "{error}");
    }

    #[test]
    fn connects_pin_to_net_of_same_name() {
        let circuit = build_with("X1([a] [y] [vdd] [vss])", &names());
        assert_eq!(
            nets(&circuit, "X1"),
            vec![net("a"), net("y"), net("vdd"), net("vss")]
        );
        assert_eq!(circuit.labeled_nets, ["a", "vdd", "vss", "y"]);
    }

    #[test]
    fn buffer() {
        let circuit = build_with(
            r"
X1([a] y [vdd] [vss])     X2(a [y] [vdd] [vss])
       |                     |
       *-------[mid]---------*
",
            &names(),
        );
        assert_eq!(
            nets(&circuit, "X1"),
            vec![net("a"), net("mid"), net("vdd"), net("vss")]
        );
        assert_eq!(
            nets(&circuit, "X2"),
            vec![net("mid"), net("y"), net("vdd"), net("vss")]
        );
        assert_eq!(circuit.labeled_nets, ["a", "mid", "vdd", "vss", "y"]);
    }

    #[test]
    fn unlabeled_net_between_instances_is_named_after_first_pin() {
        let circuit = build_with(
            r"
X1([a] y [vdd] [vss])     X2(a [y] [vdd] [vss])
       |                     |
       *---------------------*
",
            &names(),
        );
        assert_eq!(nets(&circuit, "X1")[1], net("X1.y"));
        assert_eq!(nets(&circuit, "X2")[0], net("X1.y"));
    }

    #[test]
    fn same_net_as_label_elsewhere() {
        let circuit = build_with(
            r"
X1(a [vdd])
   |
  [vdd]
",
            &pin_names(&[("X1", &["a", "vdd"])]),
        );
        assert_eq!(nets(&circuit, "X1"), vec![net("vdd"), net("vdd")]);
        assert_eq!(circuit.labeled_nets, ["vdd"]);
    }

    #[test]
    fn same_net_as_drawn_label() {
        let circuit = build_with(
            r"
[vdd]-R1-[out]

X1([vdd] [y])
",
            &names(),
        );
        assert_eq!(nets(&circuit, "R1"), vec![net("vdd"), net("out")]);
        assert_eq!(nets(&circuit, "X1")[2], net("vdd"));
    }

    #[test]
    fn plain_label_with_same_name_is_not_a_net_label() {
        let circuit = build_with(
            r"
X1(a [vdd])
   |
  [in]
",
            &pin_names(&[("X1", &["a", "vdd"])]),
        );
        assert_eq!(nets(&circuit, "X1"), vec![net("in"), net("vdd")]);
        assert_eq!(circuit.labeled_nets, ["in", "vdd"]);
    }

    #[test]
    fn wire_touching_label_joins_its_net() {
        let circuit = build_with(
            r"
X1([vdd] [vss])
    |      \
    R1      R2
",
            &names(),
        );
        assert_eq!(nets(&circuit, "R1")[0], net("vdd"));
        assert_eq!(nets(&circuit, "R2")[0], net("vss"));
    }

    #[test]
    fn wire_touching_bracket_joins_its_net() {
        let circuit = build_with(
            r"
X1([vdd]  [vss])
   |    |
   *----*-R1
",
            &names(),
        );
        assert_eq!(nets(&circuit, "R1")[0], net("vdd"));
    }

    #[test]
    fn wire_to_differently_named_net_is_an_error() {
        assert_error_at(
            r"
X1([vdd])
    |
  [vss]
",
            "net has multiple names: vdd and vss",
            4,
            3,
        );
    }

    #[test]
    fn wire_touching_bracket_diagonally_joins_its_net() {
        let circuit = build_with(
            r"
X1([vdd])
      /
     R1
",
            &names(),
        );
        assert_eq!(nets(&circuit, "R1")[0], net("vdd"));
    }

    #[test]
    fn bracket_does_not_connect_to_label_below() {
        let circuit = build_with(
            r"
X1(a [vdd])
X2(a y vss)
",
            &names(),
        );
        assert_eq!(
            nets(&circuit, "X2"),
            vec![net("X2.a"), net("X2.y"), None, net("X2.vss")]
        );
    }

    #[test]
    fn bracket_does_not_connect_to_label_above() {
        let circuit = build_with(
            r"
X1(a y vss)
X2(a [vdd])
",
            &names(),
        );
        assert_eq!(
            nets(&circuit, "X1"),
            vec![net("X1.a"), net("X1.y"), None, net("X1.vss")]
        );
    }

    #[test]
    fn brackets_on_adjacent_lines_do_not_connect() {
        let circuit = build_with(
            r"
X1(a y [vdd] [vss])
X2(a  y [vdd] [vss])
",
            &names(),
        );
        for name in ["X1", "X2"] {
            let nets = nets(&circuit, name);
            assert_eq!(nets[2..], [net("vdd"), net("vss")], "{name}");
            assert_ne!(nets[0], nets[1], "{name}");
        }
        assert_ne!(nets(&circuit, "X1")[0], nets(&circuit, "X2")[0]);
    }

    #[test]
    fn aligned_pin_lists_on_adjacent_lines() {
        let circuit = build_with(
            r"
X1([a] y [vdd] [vss])
X2([a] y [vdd] [vss])
",
            &names(),
        );
        assert_eq!(nets(&circuit, "X1")[1], net("X1.y"));
        assert_eq!(nets(&circuit, "X2")[1], net("X2.y"));
        assert_eq!(nets(&circuit, "X1")[0], net("a"));
        assert_eq!(nets(&circuit, "X2")[0], net("a"));
    }

    #[test]
    fn bracket_does_not_connect_to_net_label_bracket() {
        let circuit = build_with(
            r"
X1(a [vdd])
          [vss]
",
            &names(),
        );
        assert_eq!(nets(&circuit, "X1")[2], net("vdd"));
        assert_eq!(circuit.labeled_nets, ["vdd", "vss"]);
    }

    #[test]
    fn net_label_touching_letters_is_an_error() {
        // As with other net labels, which must not touch.
        assert_error_at(
            r"
   [vss]
X1([vdd])
",
            "net has multiple names: vdd and vss",
            3,
            4,
        );
    }

    #[test]
    fn same_name_on_several_instances() {
        let circuit = build_with("X1([vss]) X2([vss])", &names());
        assert_eq!(nets(&circuit, "X1")[3], net("vss"));
        assert_eq!(nets(&circuit, "X2")[3], net("vss"));
    }

    #[test]
    fn unconnected_pins_stay_unconnected() {
        let circuit = build_with("X1([vdd])", &names());
        assert_eq!(nets(&circuit, "X1"), vec![None, None, net("vdd"), None]);
    }

    #[test]
    fn undeclared_pin_names() {
        let circuit = build("R1([a] [b])");
        assert_eq!(nets(&circuit, "R1"), vec![net("a"), net("b")]);
    }

    #[test]
    fn undeclared_pin_names_must_have_one_letter() {
        let error = error("R1([ab])");
        assert!(error.message.contains("must have one letter"), "{error}");
        assert_eq!((error.line, error.column), (1, 4));
    }

    #[test]
    fn unlabeled_connection_fills_remaining_pin() {
        let circuit = build("[n]-R1([b])");
        assert_eq!(nets(&circuit, "R1"), vec![net("n"), net("b")]);
    }

    #[test]
    fn x_in_brackets_is_a_label() {
        let names = pin_names(&[("X1", &["x", "y"])]);
        let circuit = build_with("X1([x] [y])", &names);
        assert_eq!(nets(&circuit, "X1"), vec![net("x"), net("y")]);
    }

    #[test]
    fn label_containing_x() {
        let names = pin_names(&[("X1", &["xin", "y"])]);
        let circuit = build_with("X1([xin] y)", &names);
        assert_eq!(nets(&circuit, "X1"), vec![net("xin"), net("X1.y")]);
    }

    #[test]
    fn lone_x_is_an_error() {
        assert_error_at(
            "X1(a x)",
            "a lone x is a crossing of diagonal wires, not a pin label ([x] puts pin x on net x)",
            1,
            6,
        );
    }

    #[test]
    fn parenthesis_in_brackets() {
        assert_error_at("X1([(a)])", "nested parenthesis", 1, 5);
    }

    #[test]
    fn unknown_pin() {
        assert_error_at(
            "\nX1(a [foo])",
            "element X1 has no pin 'foo' (its pins are: a, y, vdd, vss)",
            2,
            6,
        );
    }

    #[test]
    fn pin_labeled_twice() {
        assert_error_at(
            "X1(a [a])",
            "pin 'a' of element X1 is labeled more than once",
            1,
            6,
        );
    }

    #[test]
    fn pin_labeled_twice_in_brackets() {
        assert_error_at(
            "X1([a] [a])",
            "pin 'a' of element X1 is labeled more than once",
            1,
            8,
        );
    }

    #[test]
    fn empty_name() {
        assert_error_at("X1(a [])", "net label with an empty name", 1, 6);
    }

    #[test]
    fn unmatched_opening_bracket_before_parenthesis() {
        assert_error_at("X1(a [vdd)", "unmatched opening bracket", 1, 6);
    }

    #[test]
    fn unmatched_opening_bracket_before_space() {
        assert_error_at("X1([vdd vss])", "unmatched opening bracket", 1, 4);
    }

    #[test]
    fn unmatched_opening_bracket_at_end_of_line() {
        assert_error_at("X1([vdd", "unmatched opening bracket", 1, 4);
    }

    #[test]
    fn unmatched_opening_bracket_at_end_of_shorter_line() {
        assert_error_at("X1([vdd\n[vdd]-R1-[vss]", "unmatched opening bracket", 1, 4);
    }

    #[test]
    fn unmatched_closing_bracket() {
        assert_error_at("X1(vdd])", "unmatched closing bracket", 1, 7);
    }

    #[test]
    fn nested_brackets() {
        assert_error_at("X1([[vdd]])", "unexpected character '[' in pin list", 1, 5);
    }

    #[test]
    fn upper_case_name() {
        assert_error_at("X1([VDD])", "unexpected character 'V' in pin list", 1, 5);
    }

    #[test]
    fn digits_after_the_first_letter() {
        // A bracketed pin's label is its net's name, which takes digits
        // after its first letter, as a port's name does.
        let circuit = build_with("X3([top] [b0] [b1] [bd])", &names());
        assert_eq!(
            nets(&circuit, "X3"),
            vec![net("top"), net("b0"), net("b1"), net("bd")]
        );
        assert_eq!(circuit.labeled_nets, ["b0", "b1", "bd", "top"]);
    }

    #[test]
    fn digit_first_in_name() {
        assert_error_at("X3([0b])", "unexpected character '0' in pin list", 1, 5);
    }

    #[test]
    fn digit_in_an_unbracketed_name() {
        // A pin's label alone, which names no net, is lower-case letters.
        assert_error_at("X3(top b0)", "unexpected character '0' in pin list", 1, 9);
    }

    #[test]
    fn label_before_bracket() {
        assert_error_at(
            "X1(y[a])",
            "labels in a pin list must be separated by spaces",
            1,
            5,
        );
    }

    #[test]
    fn label_after_bracket() {
        assert_error_at(
            "X1([a]y)",
            "labels in a pin list must be separated by spaces",
            1,
            7,
        );
    }

    #[test]
    fn bracket_after_bracket() {
        assert_error_at(
            "X1([a][y])",
            "labels in a pin list must be separated by spaces",
            1,
            7,
        );
    }

    #[test]
    fn free_standing() {
        assert_error_at("([vdd])", "pin label 'vdd' is not next to an element", 1, 2);
    }

    #[test]
    fn element_touching_label() {
        assert_error_at(
            r"
X1(a [vdd])
       R1
",
            "a pin list must directly follow the element's name",
            2,
            6,
        );
    }

    #[test]
    fn element_touching_bracket() {
        assert_error_at(
            r"
X1(a [vdd])
          R1
",
            "a pin list must directly follow the element's name",
            2,
            6,
        );
    }
}

mod inspect_elements_tests {
    use super::*;

    #[test]
    fn reports_labeled_and_unlabeled_connections() {
        let drawing = r"
[vss]---U1---[out]

[vss]--aU2b--[out]

[vss]--aU3---[out]

U4([inp] [out] [vdd] vss)
                      |
                     [vss]
";
        let elems = inspect_elements(drawing).expect("inspect succeeds");
        assert_eq!(elems.len(), 4);
        assert_eq!(elems[0].name, "U1");
        assert!(elems[0].labeled_pins.is_empty());
        assert!(elems[0].has_unlabeled);

        assert_eq!(elems[1].name, "U2");
        assert_eq!(elems[1].labeled_pins, vec!["a", "b"]);
        assert!(!elems[1].has_unlabeled);

        assert_eq!(elems[2].name, "U3");
        assert_eq!(elems[2].labeled_pins, vec!["a"]);
        assert!(elems[2].has_unlabeled);

        assert_eq!(elems[3].name, "U4");
        assert_eq!(elems[3].labeled_pins, vec!["inp", "out", "vdd", "vss"]);
        assert!(!elems[3].has_unlabeled);
    }

    #[test]
    fn deduplicates_multi_cell_adjacent_pin_labels_and_rejects_duplicates() {
        let drawing = r"
  [vdd]
    |
   vdd
   DUT
   vss
    |
  [vss]
";
        let elems = inspect_elements(drawing).expect("inspect succeeds");
        assert_eq!(elems.len(), 1);
        assert_eq!(elems[0].name, "DUT");
        assert_eq!(elems[0].labeled_pins, vec!["vdd", "vss"]);
        assert!(!elems[0].has_unlabeled);

        let dup = "[a]--aDUTa--[b]";
        let err = inspect_elements(dup).unwrap_err();
        assert!(
            err.message.contains("labeled more than once"),
            "{}",
            err.message
        );
    }
}
