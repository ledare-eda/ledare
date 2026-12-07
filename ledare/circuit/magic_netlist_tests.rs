// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the crate `magic_netlist`: a text of the grammar read and
//! written again, its cards' parts, and refusals in the words that
//! external_spice.py refused in.

use super::*;

fn cells() -> Vocabulary {
    let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    Vocabulary {
        subcircuits: [("nfet".to_string(), set(&["w", "l"]))].into(),
        models: [("diode".to_string(), set(&["area", "pj"]))].into(),
    }
}

const TEXT: &str = "* head\n.subckt top a b\n+ c\nX1 a b c c nfet w=1u l=0.5u ; end\n* body\nR1 a \
                    b 1.5\nC1 b c 2f\nD1 a c diode area=1p\n.ends top\n";

#[test]
fn a_text_of_the_grammar_is_written_again_as_it_was_read() {
    let spice = parse("m", TEXT, &cells(), false).expect("parsed");
    assert_eq!(spice.text(), TEXT);
    assert_eq!(spice.subckt, "top");
    assert_eq!(spice.pins, ["a", "b", "c"]);
    assert_eq!(spice.widths, [2, 1]);
    assert_eq!(spice.head, ["* head"]);
    assert_eq!(spice.tail, [""]);
    assert_eq!(spice.comments(), "* head\n* body\n\n");
    assert_eq!(
        spice.lines(None),
        [
            ".subckt top a b c",
            "X1 a b c c nfet w=1u l=0.5u",
            "R1 a b 1.5",
            "C1 b c 2f",
            "D1 a c diode area=1p",
            ".ends top",
        ]
    );
    let x1 = spice.cards().next().expect("a card");
    assert_eq!(x1.kind(), Some('X'));
    assert_eq!(x1.nodes(), ["a", "b", "c", "c"]);
    assert_eq!(x1.cell(), Some("nfet"));
    assert_eq!(x1.parameters(), [("w", "1u"), ("l", "0.5u")]);
    assert_eq!(x1.comment, " ; end");
    assert_eq!(x1.line, 4);
}

#[test]
fn a_text_outside_the_grammar_is_refused_in_the_pythons_words() {
    let refused = |text: &str, generated: bool| {
        parse("m", text, &cells(), generated)
            .expect_err("refused")
            .0
    };
    assert_eq!(
        refused(".subckt top a\nR1 a b 1\t\n.ends\n", false),
        "m: line 2 has the character '\\t', which the grammar doesn't have"
    );
    assert_eq!(
        refused(".subckt top a\nR1 a b 0.0001\n.ends\n", false),
        "m: line 2 has a resistance below 0.001 ohm, the least that the grammar has: 'R1 a b \
         0.0001'"
    );
    assert_eq!(
        refused(".subckt top a\nX1 a b nfet z=1\n.ends\n", false),
        "m: line 2 gives z, which isn't one of the parameters that the grammar gives nfet (l, w): \
         'X1 a b nfet z=1'"
    );
    assert_eq!(
        refused(".subckt top a\nC1 a b 1k\n.ends\n", false),
        "m: line 2 has a value that isn't a number of the grammar: 1k: 'C1 a b 1k'"
    );
    assert_eq!(
        refused(".subckt top a\nR1 a b 1m\n.ends\n", false),
        "m: line 2 has a value whose scale's suffix the grammar doesn't have on an R card \
         (none): 1m: 'R1 a b 1m'"
    );
    assert!(
        parse(
            "m",
            ".subckt top a\nX1 a b c c nfet w=0.1m l=93.59999f\nD1 a c diode area=0.1n \
             pj=2n\nC1 a b 0.12n\nC2 a b 0.12u\nC3 a b 0.12m\n.ends\n",
            &cells(),
            false,
        )
        .is_ok()
    );
    assert_eq!(
        refused(".subckt top a\nR1 a n# 1\n.ends\n", false),
        "m: line 2 has a node outside the grammar: n#: 'R1 a n# 1'"
    );
    assert!(parse("m", ".subckt top a\nR1 a n# 1\n.ends\n", &cells(), true).is_ok());
    assert_eq!(
        refused(".subckt top a\nX1 a x1.d nfet\n.ends\n", false),
        "m: the node x1.d is named as a node inside X1, line 2, which ngspice would join it to; \
         rename the net"
    );
    // A node of the instance's name alone is no node inside it, which
    // ledare/sim/cards_ngspice_test.py holds to ngspice.
    assert!(parse("m", ".subckt top a\nX1 a x1 nfet\n.ends\n", &cells(), false).is_ok());
    assert_eq!(
        refused(".subckt top a a\n.ends\n", false),
        "m: the subcircuit has the pin a twice"
    );
    assert_eq!(
        refused(".subckt gnd a\n.ends\n", false),
        "m: line 1 names the subcircuit gnd, which ngspice reads as the global ground's, 0, in \
         an X card but not in the .subckt card, so that the instance finds no subcircuit"
    );
    assert_eq!(
        refused("* nothing\n", false),
        "m: the text holds no subcircuit from .subckt to .ends"
    );
}

#[test]
fn magics_own_text_may_have_a_resistance_under_the_least_and_nothing_else_outside() {
    // Under the least, of the forms that Magic's `%g` writes it in, and
    // nought: the extraction joins each such resistor's two nodes.
    let text = ".subckt top a\nR1 a n# 0.0001\nR2 a.t0 a.t1 9.33333e-05\nR3 a a.t1 0\n.ends\n";
    let spice = parse_extracted("m", text, &cells()).expect("parsed");
    assert_eq!(spice.text(), text);
    assert_eq!(
        parse("m", text, &cells(), true).expect_err("refused").0,
        "m: line 2 has a resistance below 0.001 ohm, the least that the grammar has: 'R1 a n# \
         0.0001'"
    );
    // The rest of the grammar holds as it does of a generated text.
    for (text, refusal) in [
        (
            ".subckt top a\nR1 a b 1m\n.ends\n",
            "m: line 2 has a value whose scale's suffix the grammar doesn't have on an R card \
             (none): 1m: 'R1 a b 1m'",
        ),
        (
            ".subckt top a\nR1 a b -1\n.ends\n",
            "m: line 2 has a value that isn't a number of the grammar: -1: 'R1 a b -1'",
        ),
    ] {
        assert_eq!(
            parse_extracted("m", text, &cells()).expect_err("refused").0,
            refusal
        );
    }
}

#[test]
fn a_configuration_that_gives_a_cell_the_netlisters_parameter_is_refused() {
    assert_eq!(vocabulary(None), Ok(Vocabulary::default()));
    let mut pdk = Pdk {
        name: "p".into(),
        ..Default::default()
    };
    let mosfet_parameters = vec!["Ledare_Stress_x".to_string()];
    pdk.device_classes.push(Default::default());
    assert_eq!(
        vocabulary(Some((&pdk, &mosfet_parameters))),
        Err(
            "p:  may be given Ledare_Stress_x, but only the netlister writes a parameter whose \
             name begins with ledare_stress"
                .to_string()
        )
    );
}

#[test]
fn edited_fields_are_written_as_the_python_writes_them() {
    // Pins shortened past the `+` line's width, as `dataclasses.replace`
    // leaves them: the line of its pins that there are, none.
    let mut spice = parse("m", ".subckt foo a b\n+ c\n.ends\n", &cells(), false).expect("parsed");
    spice.pins.truncate(1);
    assert_eq!(spice.text(), ".subckt foo a\n+\n.ends\n");
    spice.pins.clear();
    spice.widths.push(4);
    assert_eq!(spice.text(), ".subckt foo\n+\n+\n.ends\n");
    // Widths whose sum overflows: the line of every pin after the first, as
    // Python's slice of a larger int gives them.
    let mut spice = parse("m", ".subckt foo a b\n+ c\n.ends\n", &cells(), false).expect("parsed");
    spice.widths = vec![1, usize::MAX];
    assert_eq!(spice.text(), ".subckt foo a\n+ b c\n.ends\n");
    spice.widths = vec![usize::MAX, usize::MAX, 1];
    assert_eq!(spice.text(), ".subckt foo a b c\n+\n+\n.ends\n");
    // A card of no words, or of parameters alone, has none of the parts
    // that the Python's raised its IndexError of.
    let empty = Card {
        words: Vec::new(),
        line: 1,
        comment: " ;x".to_string(),
    };
    assert_eq!(
        (empty.name(), empty.kind(), empty.cell()),
        (None, None, None)
    );
    assert_eq!(empty.nodes(), Vec::<&str>::new());
    assert_eq!(empty.text(), " ;x");
    let parameters = Card {
        words: vec!["a=1".to_string()],
        line: 1,
        comment: String::new(),
    };
    assert_eq!((parameters.kind(), parameters.cell()), (Some('a'), None));
}

#[test]
fn a_cell_of_an_empty_parameter_alone_names_none() {
    let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    let cells = Vocabulary {
        subcircuits: [("nfet".to_string(), set(&[""]))].into(),
        models: BTreeMap::new(),
    };
    assert_eq!(
        parse(
            "m",
            ".subckt top a\nX0 a nfet bad=1\n.ends\n",
            &cells,
            false
        )
        .expect_err("refused")
        .0,
        "m: line 2 gives bad, which isn't one of the parameters that the grammar gives nfet \
         (none): 'X0 a nfet bad=1'"
    );
}

#[test]
fn a_header_of_many_pins_is_read_in_linear_time() {
    // 8,000 pins took 5.9 s where each pin's check wrote the line's repr,
    // 0.36 s at 2,000: quadratic. Read once, they take milliseconds, and
    // four times as many take about four times as long.
    let header = |pins: usize| {
        let names: Vec<String> = (0..pins).map(|k| format!("p{k}")).collect();
        format!(".subckt top {}\n.ends\n", names.join(" "))
    };
    let time = |pins: usize| {
        let text = header(pins);
        let start = std::time::Instant::now();
        parse("m", &text, &cells(), false).expect("parsed");
        start.elapsed()
    };
    let (small, large) = (time(2_000), time(8_000));
    assert!(
        large.as_secs_f64() < 0.5 && large < small * 16 + std::time::Duration::from_millis(20),
        "2,000 pins in {small:?}, 8,000 in {large:?}"
    );
}
