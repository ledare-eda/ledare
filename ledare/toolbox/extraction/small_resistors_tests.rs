// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use magic_netlist::{Spice, Vocabulary};

use super::fold;

/// `text`, Magic's netlist of a module of `nfet`s, parsed as the
/// extraction parses it.
fn parsed(text: &str) -> Spice {
    let cells = Vocabulary {
        subcircuits: [(
            "nfet".to_string(),
            ["w", "l"].iter().map(|n| n.to_string()).collect(),
        )]
        .into(),
        ..Default::default()
    };
    magic_netlist::parse_extracted("m", text, &cells).expect("parsed")
}

#[test]
fn a_netlist_without_a_resistor_under_the_least_is_as_it_was() {
    let text = ".subckt m a b\nX0 a b a.t0 b nfet w=1u l=1u\nR0 a a.t0 0.001\nC0 a b 1f\nC1 \
                a b 2f\n.ends\n";
    let spice = parsed(text);
    assert_eq!(fold(&spice).expect("folded"), spice);
}

#[test]
fn an_inner_node_of_one_resistor_between_two_terminals_is_one_node() {
    // A NOR's series node between two one-finger transistors, as Magic
    // wrote it: one resistor between their terminals, each with its share
    // of the net's capacitance to the substrate.
    let spice = parsed(
        ".subckt m a b vdd vss y\nX0 y.t2 b x.t1 vdd nfet w=1u l=1u\nX2 x.t0 a vdd vdd nfet w=1u \
         l=1u\nC0 x.t0 vdd 0.29808f\nC1 x.t0 a 0.0325335f\nR16 x.t1 x.t0 0.000933333\nC16 x.t0 \
         vss 0.0402249f ; **FLOATING\nC17 x.t1 vss 0.0402249f ; **FLOATING\n.ends\n",
    );
    // x.t1, named first, keeps its name.
    assert_eq!(
        fold(&spice).expect("folded").text(),
        ".subckt m a b vdd vss y\nX0 y.t2 b x.t1 vdd nfet w=1u l=1u\nX2 x.t1 a vdd vdd nfet w=1u \
         l=1u\nC0 x.t1 vdd 0.29808f\nC1 x.t1 a 0.0325335f\nC16 x.t1 vss 0.0804498f ; \
         **FLOATING\n.ends\n"
    );
}

#[test]
fn a_chain_of_resistors_under_the_least_is_one_node_and_a_resistor_across_it_is_left_out() {
    let spice = parsed(
        ".subckt m p\nX0 p g n.t2 n.t0 nfet w=1u l=1u\nR0 n.t0 n.n1 0.0002\nR1 n.n1 n.t2 \
         0.0003\nR2 n.t0 n.t2 5\nR3 n.t2 p 7\nC0 n.n1 n.t2 1f\n.ends\n",
    );
    assert_eq!(
        fold(&spice).expect("folded").text(),
        ".subckt m p\nX0 p g n.t2 n.t2 nfet w=1u l=1u\nR3 n.t2 p 7\n.ends\n"
    );
}

#[test]
fn a_pin_keeps_its_name_and_capacitors_that_nothing_joined_keep_their_cards() {
    let spice = parsed(
        ".subckt m a b\nX0 a.t0 b a.t0 b nfet w=1u l=1u\nR0 a.t0 a 0\nC0 a b 1f\nC1 b a 2f\nC2 \
         a.t0 b 4f\nC3 b b.t1 8f\nC4 b.t1 b 16f\n.ends\n",
    );
    // a's pair with b is three cards, the first's of their sum; b's with
    // b.t1, which nothing joined, keeps its two.
    assert_eq!(
        fold(&spice).expect("folded").text(),
        ".subckt m a b\nX0 a b a b nfet w=1u l=1u\nC0 a b 7f\nC3 b b.t1 8f\nC4 b.t1 b 16f\n.ends\n"
    );
}

#[test]
fn two_pins_that_resistors_under_the_least_join_are_refused() {
    let spice =
        parsed(".subckt m a b\nX0 a b n b nfet w=1u l=1u\nR0 a n 0.0004\nR1 n b 9.5e-05\n.ends\n");
    assert_eq!(
        fold(&spice).expect_err("refused"),
        "m: line 4 joins the pins a and b by less than 0.001 ohm, the least resistance of \
         Ledare's netlists, under which the extraction joins a resistor's two nodes, which would \
         lose one of the pins: 'R1 n b 9.5e-05'"
    );
}
