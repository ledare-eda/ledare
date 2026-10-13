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
        Err(error) => panic!("unexpected parse error: {error}\n{drawing}"),
    }
}

fn build(drawing: &str) -> Connectivity {
    build_with(drawing, &PinNames::new())
}

fn error_with(drawing: &str, names: &PinNames) -> ParseError {
    match parse(drawing, names) {
        Ok(connectivity) => panic!("expected a parse error, got {connectivity:?}\n{drawing}"),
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
        let circuit = build("\n        NEWNAME\n      ");
        assert_eq!(element(&circuit, "NEWNAME").pins, vec![]);
    }

    #[test]
    fn elements_cannot_appear_twice() {
        assert_error(
            "\n        CP CP\n      ",
            "element CP appears more than once",
        );
    }

    #[test]
    fn elements_are_not_connected_without_wires() {
        let circuit = build("\n        CP VP\n      ");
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
        assert_resistor_on("\n        R---[Gnd]\n      ", "Gnd");
    }

    #[test]
    fn number() {
        assert_resistor_on("\n        R---[G1]\n      ", "G1");
    }

    #[test]
    fn wire_to_the_left() {
        assert_resistor_on("\n        R---[GND]\n      ", "GND");
    }

    #[test]
    fn wire_to_the_right() {
        assert_resistor_on("\n        [GND]---R\n      ", "GND");
    }

    #[test]
    fn wire_from_the_top() {
        assert_resistor_on("\n          R\n          |\n        [GND]\n      ", "GND");
    }

    #[test]
    fn wire_from_the_bottom() {
        assert_resistor_on("\n        [GND]\n          |\n          R\n      ", "GND");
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
            "\n        [GND]---[VDD]\n      ",
            "net has multiple names: GND and VDD",
        );
    }

    #[test]
    fn net_can_be_connected_to_itself() {
        build("\n        [GND]---[GND]\n      ");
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
        error("\n        [GND-VDD]\n      ");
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
        error("\n        [GN D]\n      ");
    }

    #[test]
    fn unterminated_label_fails() {
        error("\n        [GND\n      ");
    }

    #[test]
    fn lone_closing_bracket_fails() {
        error("\n        ]\n      ");
    }

    #[test]
    fn lone_opening_bracket_fails() {
        error("\n        [\n      ");
    }

    #[test]
    fn label_without_opening_bracket_fails() {
        error("\n        GND]\n      ");
    }

    #[test]
    fn label_must_end_on_the_same_line() {
        error("\n        [GND\n        ]\n      ");
    }
}

mod wires {
    use super::*;

    fn assert_connected(drawing: &str) {
        assert!(
            connected(&build(drawing), "CP", "VP"),
            "not connected:\n{drawing}"
        );
    }

    fn assert_not_connected(drawing: &str) {
        assert!(
            !connected(&build(drawing), "CP", "VP"),
            "connected:\n{drawing}"
        );
    }

    mod horizontal {
        use super::*;

        #[test]
        fn interrupted_wire_does_not_connect() {
            assert_not_connected("\n          CP- -VP\n        ");
        }

        #[test]
        fn short_wire_connects() {
            assert_connected("\n          CP-VP\n        ");
        }

        #[test]
        fn long_wire_connects() {
            assert_connected("\n          CP---VP\n        ");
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
            assert_not_connected("\n          CP------\n              VP\n        ");
        }
    }

    mod vertical {
        use super::*;

        #[test]
        fn left() {
            assert_connected("\n          CP\n          |\n          VP\n        ");
        }

        #[test]
        fn right() {
            assert_connected("\n          CP\n           |\n          VP\n        ");
        }

        #[test]
        fn beyond_left_does_not_connect() {
            assert_not_connected("\n          CP\n          |\n           VP\n        ");
        }

        #[test]
        fn beyond_right_does_not_connect() {
            assert_not_connected("\n          CP\n           |\n        VP\n        ");
        }

        #[test]
        fn passing_by_does_not_connect() {
            assert_not_connected("\n          CP\n          |\n          |VP\n        ");
        }
    }

    mod diagonal {
        use super::*;

        #[test]
        fn left_corner() {
            assert_connected("\n          CP\n            \\\n             VP\n        ");
        }

        #[test]
        fn beyond_top_left_corner_does_not_connect() {
            assert_not_connected("\n          CP\n            \\\n              VP\n        ");
        }

        #[test]
        fn beyond_bottom_right_corner_does_not_connect() {
            assert_not_connected("\n          CP\n             \\\n              VP\n        ");
        }

        #[test]
        fn right_corner() {
            assert_connected("\n             CP\n            /\n          VP\n        ");
        }

        #[test]
        fn beyond_top_right_corner_does_not_connect() {
            assert_not_connected("\n              CP\n             /\n          VP\n        ");
        }

        #[test]
        fn beyond_bottom_left_corner_does_not_connect() {
            assert_not_connected("\n              CP\n            /\n          VP\n        ");
        }

        #[test]
        fn middle_left() {
            assert_connected("\n          CP\n           \\\n           VP\n        ");
        }

        #[test]
        fn middle_right() {
            assert_connected("\n           CP\n           / \n          VP\n        ");
        }

        #[test]
        fn forward_wire_passing_by_on_the_left_does_not_connect() {
            assert_not_connected(
                "\n                /\n               /CP\n              /\n            VP\n          ",
            );
        }

        #[test]
        fn forward_wire_passing_by_on_the_right_does_not_connect() {
            assert_not_connected(
                "\n                /\n             CP/\n              /\n            VP\n          ",
            );
        }

        #[test]
        fn backward_wire_passing_by_on_the_right_does_not_connect() {
            assert_not_connected(
                "\n            CP\n              \\\n             VP\\\n                \\\n          ",
            );
        }

        #[test]
        fn backward_wire_passing_by_on_the_left_does_not_connect() {
            assert_not_connected(
                "\n            CP\n              \\\n               \\VP\n                \\\n          ",
            );
        }
    }

    mod stars {
        use super::*;

        #[test]
        fn horizontally() {
            assert_connected("\n          CP-*-VP\n        ");
        }

        #[test]
        fn connects_only_once() {
            let circuit = build("\n          CP-*\n             VP\n        ");
            assert!(connected(&circuit, "CP", "VP"));
            assert_eq!(nets(&circuit, "CP").len(), 1);
            assert_eq!(nets(&circuit, "VP").len(), 1);
            assert_eq!(nets(&circuit, "CP"), nets(&circuit, "VP"));
        }

        #[test]
        fn vertically() {
            assert_connected(
                "\n          CP\n          |\n          *\n          |\n          VP\n        ",
            );
        }

        #[test]
        fn diagonally_forward() {
            assert_connected(
                "\n          CP\n            \\\n             *\n              \\\n               VP\n        ",
            );
        }

        #[test]
        fn diagonally_backward() {
            assert_connected(
                "\n               CP\n              /\n             *\n            /\n          VP\n        ",
            );
        }

        #[test]
        fn directly_at_element() {
            assert_connected("\n          VP-*CP\n        ");
        }

        #[test]
        fn stars_connect_to_each_other() {
            assert_connected("\n          VP-**-CP\n        ");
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
            assert_connected("\n          CP-+-VP\n        ");
        }

        #[test]
        fn vertical_wire_connects() {
            assert_connected(
                "\n          CP\n          |\n          +\n          |\n          VP\n        ",
            );
        }

        #[test]
        fn right_angles_do_not_connect() {
            assert_not_connected("\n            CP\n            |\n            +-VP\n          ");
            assert_not_connected(
                "\n               CP\n               |\n            VP-+\n          ",
            );
            assert_not_connected("\n            +-VP\n            |\n            CP\n          ");
            assert_not_connected(
                "\n            VP-+\n               |\n               CP\n          ",
            );
        }

        #[test]
        fn diagonal_angles_do_not_connect() {
            assert_not_connected(
                "\n                  CP\n                 /\n            VP--+\n          ",
            );
            assert_not_connected(
                "\n            CP\n              \\\n               +--VP\n          ",
            );
            assert_not_connected(
                "\n            VP--+\n                 \\\n                  CP\n          ",
            );
            assert_not_connected(
                "\n               +--VP\n              /\n            CP\n          ",
            );
        }
    }

    mod crossings {
        use super::*;

        #[test]
        fn forward_wire_connects() {
            assert_connected(
                "\n               CP\n              /\n             x\n            /\n          VP\n        ",
            );
        }

        #[test]
        fn backward_wire_connects() {
            assert_connected(
                "\n          CP\n            \\\n             x\n              \\\n               VP\n        ",
            );
        }

        #[test]
        fn right_angles_between_diagonals_do_not_connect() {
            assert_not_connected(
                "\n            CP   VP\n              \\ /\n               x\n          ",
            );
            assert_not_connected(
                "\n               x\n              / \\\n            CP   VP\n          ",
            );
            assert_not_connected(
                "\n            VP\n              \\\n               x\n              /\n            CP\n          ",
            );
            assert_not_connected(
                "\n              VP\n             /\n            x\n             \\\n              CP\n          ",
            );
        }

        #[test]
        fn straight_wires_do_not_connect() {
            assert_not_connected(
                "\n               CP\n               |\n               x\n              /\n            VP\n          ",
            );
            assert_not_connected("\n            CP-x\n              /\n            VP\n          ");
            assert_not_connected(
                "\n               x-CP\n              /\n            VP\n          ",
            );
            assert_not_connected(
                "\n            VP\n              \\\n               x\n               |\n               CP\n          ",
            );
        }
    }
}

mod single_letter_pin_labels {
    use super::*;

    #[test]
    fn label_a_at_start_of_name() {
        let circuit = build("\n          CP--aVP\n        ");
        assert!(connected(&circuit, "CP", "VP"));
        assert_eq!(nets(&circuit, "CP").len(), 1);
        assert_eq!(nets(&circuit, "VP"), nets(&circuit, "CP"));
    }

    #[test]
    fn label_b_at_start_of_name() {
        let circuit = build("\n          CP--bVP\n        ");
        assert!(connected(&circuit, "CP", "VP"));
        let vp = nets(&circuit, "VP");
        assert_eq!(vp.len(), 2);
        assert_eq!(vp[0], None);
        assert_eq!(vp[1], nets(&circuit, "CP")[0]);
    }

    #[test]
    fn label_a_at_end_of_name() {
        let circuit = build("\n          VPa--CP\n        ");
        assert_eq!(nets(&circuit, "VP"), nets(&circuit, "CP"));
    }

    #[test]
    fn label_b_at_end_of_name() {
        let circuit = build("\n          VPb--CP\n        ");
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
        assert_two_pins("\n              a--CP\n            VP\n              b--CP2\n          ");
    }

    #[test]
    fn just_the_first_pin_labeled() {
        assert_two_pins("\n              a--CP\n            VP\n              *--CP2\n          ");
    }

    #[test]
    fn just_the_second_pin_labeled() {
        assert_two_pins("\n              *--CP\n            VP\n              b--CP2\n          ");
    }

    #[test]
    fn label_above_the_name() {
        assert!(connected(
            &build("\n          CP--a\n              VP\n        "),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn label_below_the_name() {
        assert!(connected(
            &build("\n              VP\n          CP--a\n        "),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn label_at_start_of_line() {
        assert!(connected(&build("aVP\n|\nCP"), "CP", "VP"));
    }

    #[test]
    fn label_cannot_be_used_by_two_elements() {
        assert_error(
            "\n          VP\n          a\n          CP\n        ",
            "is used by multiple elements",
        );
    }

    #[test]
    fn labels_have_one_letter() {
        assert_error(
            "\n          VP\n          ab\n        ",
            "must have one letter",
        );
    }

    #[test]
    fn lower_case_name_is_an_unused_pin_label() {
        assert_error(
            "\n          elm\n        ",
            "pin label 'elm' is not next to an element",
        );
    }

    #[test]
    fn element_names_must_not_contain_lower_case() {
        assert_error("\n          ElM\n        ", "contains lower case letters");
    }
}

mod multi_letter_pin_labels {
    use super::*;

    fn names() -> PinNames {
        pin_names(&[("VP", &["pos", "neg"]), ("CP", &["p", "n"])])
    }

    #[test]
    fn label_pos_at_start_of_name() {
        let circuit = build_with("\n          CP--posVP\n        ", &names());
        assert_eq!(nets(&circuit, "VP")[0], nets(&circuit, "CP")[0]);
        assert!(nets(&circuit, "VP")[0].is_some());
    }

    #[test]
    fn label_neg_at_start_of_name() {
        let circuit = build_with("\n          CP--negVP\n        ", &names());
        let vp = nets(&circuit, "VP");
        assert_eq!(vp[0], None);
        assert_eq!(vp[1], nets(&circuit, "CP")[0]);
    }

    #[test]
    fn label_pos_at_end_of_name() {
        let circuit = build_with("\n          VPpos--CP\n        ", &names());
        assert_eq!(nets(&circuit, "VP")[0], nets(&circuit, "CP")[0]);
    }

    #[test]
    fn label_neg_at_end_of_name() {
        let circuit = build_with("\n          VPneg--CP\n        ", &names());
        let vp = nets(&circuit, "VP");
        assert_eq!(vp[0], None);
        assert_eq!(vp[1], nets(&circuit, "CP")[0]);
    }

    #[test]
    fn single_letter_labels_from_names() {
        let circuit = build_with("\n          R1-pCPn--R2\n        ", &names());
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
            "\n              pos--CP\n            VP\n              neg--CP2\n          ",
        );
    }

    #[test]
    fn just_the_first_pin_labeled() {
        assert_two_pins(
            "\n              pos--CP\n            VP\n              *--CP2\n          ",
        );
    }

    #[test]
    fn just_the_second_pin_labeled() {
        assert_two_pins(
            "\n              *--CP\n            VP\n              neg--CP2\n          ",
        );
    }

    #[test]
    fn label_above_the_name() {
        let circuit = build_with("\n          CP--pos\n              VP\n        ", &names());
        assert!(connected(&circuit, "CP", "VP"));
    }

    #[test]
    fn label_below_the_name() {
        let circuit = build_with("\n              VP\n          CP--pos\n        ", &names());
        assert!(connected(&circuit, "CP", "VP"));
    }

    #[test]
    fn label_at_start_of_line() {
        assert!(connected(&build_with("posVP\n|\nCP", &names()), "CP", "VP"));
    }

    #[test]
    fn label_cannot_be_used_by_two_elements() {
        assert_error_with(
            "\n          VP\n          pos\n          CP\n        ",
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
            "\n          VPhej\n        ",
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
            &build_with("\n          CP-VP()\n        ", &names()),
            "CP",
            "VP"
        ));
    }

    #[test]
    fn closing_parenthesis_does_not_connect() {
        assert!(!connected(
            &build_with("\n          CP()-VP\n        ", &names()),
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
            "\n          R1)\n        ",
            &names(),
            "unmatched closing parenthesis",
        );
    }

    #[test]
    fn unterminated_pin_list() {
        assert_error_with(
            "\n          VP(pos\n        ",
            &names(),
            "unmatched opening parenthesis",
        );
    }

    #[test]
    fn nested_parentheses() {
        assert_error_with(
            "\n          VP(pos())\n        ",
            &names(),
            "nested parenthesis",
        );
    }

    #[test]
    fn comma_in_pin_list() {
        assert_error_with(
            "\n          VP(pos, neg)\n        ",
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
            "\n          (label)\n        ",
            &names(),
            "is not next to an element",
        );
    }

    #[test]
    fn pin_list_not_directly_after_element() {
        assert_error_with(
            "\n          VP (label)\n        ",
            &names(),
            "is not next to an element",
        );
    }

    #[test]
    fn pin_list_below_element() {
        assert_error_with(
            "\n          VP\n           (pos)\n        ",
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
            "\n  A\n  |\nB-R-C\n",
            &names,
            "element R has 3 connections but only 2 pins",
        );
    }

    #[test]
    fn errors_have_positions() {
        let error = error("\n  R1 ~ R2\n");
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
        let drawing = [
            "           [n4]",
            "            |",
            "            s",
            "  [n1]---gMP1b---[n3]",
            "           d",
            "           |",
            "          [n2]",
        ]
        .join("\n");
        let circuit = build_with(&drawing, &names);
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
        let drawing = ["RB", " n", " p", "RA"].join("\n");
        let circuit = build_with(&drawing, &names);
        assert_eq!(nets(&circuit, "RB"), vec![None, net("RB.n")]);
        assert_eq!(nets(&circuit, "RA"), vec![net("RA.p"), None]);
    }

    #[test]
    fn pin_labels_may_contain_x() {
        let names = pin_names(&[("X1", &["xin", "outx"]), ("X2", &["aux", "b"])]);
        let circuit = build_with("[a]---xinX1outx---[b]\n\n[c]-auxX2", &names);
        assert_eq!(nets(&circuit, "X1"), vec![net("a"), net("b")]);
        assert_eq!(nets(&circuit, "X2"), vec![net("c"), None]);
    }

    #[test]
    fn pin_list_labels_may_contain_x() {
        let names = pin_names(&[("X1", &["xin", "y"])]);
        let circuit = build_with("X1(xin y)\n   |   |\n  [a] [b]", &names);
        assert_eq!(nets(&circuit, "X1"), vec![net("a"), net("b")]);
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
