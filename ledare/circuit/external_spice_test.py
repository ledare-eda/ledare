# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests external_spice.py, the grammar of a module of external SPICE's
text, which Ledare parses and writes: each form that it accepts, as it
writes it, with the cells and parameters of each PDK's descriptor, and each
that it refuses, naming the line; ledare/sim/external_spice_ngspice_test.py
holds what it writes to ngspice, and ledare/pdk/vocabulary_test.py what
the descriptors' cells take."""

from __future__ import annotations

import unittest

from ledare.circuit import external_spice
from ledare.circuit.external_spice import SpiceError, number, parse, vocabulary
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import simulation_pb2
from ledare.pdk import testing as pdk_testing

_GF180 = vocabulary(pdk_testing.load("gf180mcuD"))
_SKY130 = vocabulary(pdk_testing.load("sky130A"))

# As Magic extracts a block on gf180mcuD, and Ledare names its nets and
# gives its transistors their diffusion.
_EXTRACTED = """\
* ledare: extracted from the GDS with sha256 5c1e
* NGSPICE file created from dut.ext - technology: gf180mcuD
* ledare: device X0 at 0 0

.subckt dut a y vdd
+ vss b0
X0 y a.t1 vss vss nfet_03v3 ad=0.26p pd=1.52u w=1u l=0.5u nrd=0.164556 sa=6.56e-06
R0 a a.t1 2.0
C1 XX1.mid vss 0.0597004f ; **FLOATING
C2 y vss 1.2e-05f
XC3 y vss cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u
XR4 a y vss ppolyf_u_1k r_width=1u r_length=10u
D5 vss y diode_nd2ps_03v3 pj=4u area=1p
.ends
"""


class VocabularyTest(unittest.TestCase):
    def test_the_descriptors_cells_and_parameters(self) -> None:
        mosfets = frozenset(
            ("w", "l", "ad", "as", "pd", "ps", "nrd", "nrs", "sa", "sb")
        )
        self.assertEqual(_GF180.subcircuits["nfet_03v3"], mosfets)
        self.assertEqual(_GF180.subcircuits["pfet_06v0"], mosfets)
        self.assertEqual(
            _GF180.subcircuits["cap_mim_2f0_m4m5_noshield"], {"c_width", "c_length"}
        )
        self.assertEqual(_GF180.subcircuits["cap_mim_2f0fF"], {"c_width", "c_length"})
        self.assertEqual(_GF180.subcircuits["ppolyf_u_1k"], {"r_width", "r_length"})
        self.assertEqual(_GF180.models["diode_nd2ps_03v3"], {"area", "pj"})
        self.assertNotIn("diode_nd2ps_03v3", _GF180.subcircuits)
        self.assertEqual(_SKY130.subcircuits["sky130_fd_pr__nfet_01v8"], mosfets)
        self.assertEqual(_SKY130.subcircuits["sky130_fd_pr__cap_mim_m3_1"], {"w", "l"})
        self.assertEqual(_SKY130.subcircuits["sky130_fd_pr__res_high_po_0p35"], {"l"})
        self.assertEqual(
            _SKY130.subcircuits["sky130_fd_pr__diode_pw2nd_05v5"], {"area", "perim"}
        )
        self.assertEqual(_SKY130.models, {})
        self.assertEqual(vocabulary(None), external_spice.Vocabulary({}, {}))

    def test_a_configuration_may_not_give_the_netlisters_parameter(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        simulation = simulation_pb2.Simulation()
        simulation.CopyFrom(pdk_lib.simulation_of(pdk))
        simulation.mosfet_parameters.append("ledare_stress_on")
        with self.assertRaisesRegex(ValueError, "only the netlister writes"):
            vocabulary(pdk_lib.with_simulation(pdk.descriptor, simulation))


class ParseTest(unittest.TestCase):
    def test_what_magic_extracts(self) -> None:
        spice = parse("dut", _EXTRACTED, _GF180)
        self.assertEqual(
            (spice.subckt, spice.pins), ("dut", ("a", "y", "vdd", "vss", "b0"))
        )
        self.assertEqual(
            spice.lines(),
            [
                ".subckt dut a y vdd vss b0",
                "X0 y a.t1 vss vss nfet_03v3 ad=0.26p pd=1.52u w=1u l=0.5u "
                "nrd=0.164556 sa=6.56e-06",
                "R0 a a.t1 2.0",
                "C1 XX1.mid vss 0.0597004f",
                "C2 y vss 1.2e-05f",
                "XC3 y vss cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
                "XR4 a y vss ppolyf_u_1k r_width=1u r_length=10u",
                "D5 vss y diode_nd2ps_03v3 pj=4u area=1p",
                ".ends",
            ],
        )
        # The whole text, its comments and continuation as they were.
        self.assertEqual(spice.text(), _EXTRACTED)
        self.assertEqual(
            spice.comments,
            "* ledare: extracted from the GDS with sha256 5c1e\n"
            "* NGSPICE file created from dut.ext - technology: gf180mcuD\n"
            "* ledare: device X0 at 0 0\n\n\n",
        )
        x0, r0, c1, *_, d5 = spice.cards
        self.assertEqual(
            (x0.kind, x0.nodes, x0.cell, x0.line),
            ("X", ("y", "a.t1", "vss", "vss"), "nfet_03v3", 7),
        )
        self.assertEqual(x0.parameters["sa"], "6.56e-06")
        self.assertEqual((r0.kind, r0.nodes, r0.value), ("R", ("a", "a.t1"), "2.0"))
        self.assertEqual(c1.comment, " ; **FLOATING")
        self.assertEqual(
            (d5.kind, d5.nodes, d5.cell), ("D", ("vss", "y"), "diode_nd2ps_03v3")
        )
        # `.ends` with the subcircuit's name, and Ledare's own comments.
        named = parse("dut", ".subckt dut a\n* c\nR0 a b 1\n.ends dut\n*\n", _GF180)
        self.assertEqual(named.lines()[-1], ".ends dut")

    def test_each_scale_that_magic_writes_a_parameter_in(self) -> None:
        """Magic's ext2spice chooses a parameter's suffix by its magnitude:
        a shared diffusion of 0.36 um by 0.26 um in femto, a diode's area
        over 100 um^2 in nano, a width over 100 um in milli, and a
        capacitance over 100 pF in nano, over 100 nF in micro and over
        100 uF in milli, as Magic 8.3.703 writes 120 nF and 120 uF."""
        cards = (
            "X5 vin a b vss nfet_03v3 ad=0.1584p pd=1.6u as=93.59999f ps=0.88u "
            "w=0.36u l=2u",
            "X6 vin a b vss nfet_03v3 ad=0.12345n pd=0.20072m w=0.1m l=0.5u",
            "D7 vss y diode_nd2ps_03v3 pj=40u area=0.1n",
            "C8 vin vss 0.12n",
            "C9 vin vss 0.12u",
            "C10 vin vss 0.12m",
        )
        text = ".subckt dut a\n" + "\n".join(cards) + "\n.ends\n"
        x5, x6, d7, c8, c9, c10 = parse("dut", text, _GF180).cards
        self.assertAlmostEqual(number(x5.parameters["as"], -12), 0.09359999)
        self.assertAlmostEqual(number(x6.parameters["ad"], -12), 123.45)
        self.assertAlmostEqual(number(x6.parameters["w"], -6), 100.0)
        self.assertAlmostEqual(number(d7.parameters["area"], -12), 100.0)
        self.assertAlmostEqual(number(c8.value, -12), 120.0)
        self.assertAlmostEqual(number(c9.value, -9), 120.0)
        self.assertAlmostEqual(number(c10.value, -6), 120.0)

    def test_magics_own_names(self) -> None:
        """Magic's text, before the extraction names its nets, has the
        names that Magic made up for nets without a label, which end in
        "#"; no other text does, nor a node of a net's network."""
        card = "C0 a_9_9# vss 1f"
        text = f".subckt dut a\n{card}\n.ends\n"
        self.assertEqual(
            parse("dut", text, _GF180, generated=True).cards[0].nodes,
            ("a_9_9#", "vss"),
        )
        with self.assertRaisesRegex(SpiceError, "line 2 has a node outside"):
            parse("dut", text, _GF180)
        with self.assertRaisesRegex(SpiceError, "line 2 has a node outside"):
            parse("dut", text.replace("a_9_9#", "a_9_9.t1#"), _GF180, generated=True)

    def test_numbers(self) -> None:
        for value, power, expected in (
            ("1", 0, 1.0),
            ("2.0", 0, 2.0),
            ("1e-3", 0, 1e-3),
            ("1e+3", 0, 1e3),
            ("1e-03", 0, 1e-3),
            ("2f", 0, 2e-15),
            ("1.2e-05f", 0, 1.2e-20),
            ("1p", 0, 1e-12),
            ("1u", 0, 1e-6),
            ("2n", 0, 2e-9),
            ("3m", 0, 3e-3),
            ("93.59999f", -12, 0.09359999),
            ("0.0597004f", -15, 0.0597004),
            ("3p", -15, 3000.0),
            ("1e-15", -15, 1.0),
            ("0e-99", 0, 0.0),
            ("9" * 21 + "e+99", 0, 1e120),
        ):
            with self.subTest(value=value, power=power):
                self.assertAlmostEqual(
                    number(value, power), expected, delta=1e-12 * expected
                )
        # Python's reading, digits and exponent, times its suffix's scale.
        self.assertEqual(number("0.0597004f"), float("0.0597004") * 1e-15)
        self.assertEqual(number("0.0597004f", -15), float("0.0597004"))
        # Of what ngspice reads otherwise, or past a double's normal range,
        # or no producer writes: a sign, `mil`, `a`, `meg`, `k`, a
        # unit after the scale, RKM, an upper case, a "." at an end, an
        # exponent of three digits, a mantissa of 22 digits.
        for value in (
            "-1",
            "+1",
            "1mil",
            "1a",
            "1meg",
            "1k",
            "1uF",
            "1F",
            "1E3",
            "4k7",
            "e3",
            "1e",
            "1e3",
            ".5",
            "5.",
            "1e100",
            "0e309",
            "1e-100",
            "1" * 22,
            "{1}",
            "'1'",
            "٥",
            "١.٥e-٣",
        ):
            with self.subTest(value=value):
                with self.assertRaises(SpiceError):
                    number(value)

    def test_what_it_refuses(self) -> None:
        """Each, naming the module and the line."""
        card = "X0 y a vss vss nfet_03v3 w=1u l=0.5u"
        for lines, line, message in (
            (["﻿.subckt dut a"], 1, "character"),
            ([".subckt dut a", card + "\r"], 2, "character"),
            ([".subckt dut a", card.replace(" ", "\t", 1)], 2, "character"),
            ([".subckt dut a", card + "\x00"], 2, "character"),
            ([".subckt dut a", card + " µ"], 2, "character"),
            ([".subckt dut a", "  " + card], 2, "blank"),
            ([".subckt dut a", card + " "], 2, "blank"),
            ([".subckt dut a", card.replace(" w=", "  w=")], 2, "blank"),
            ([".subckt dut a", card.replace(" w=", " w = ")], 2, "positional word"),
            ([".subckt dut a", "M0 y a vss vss nfet_03v3 w=1u"], 2, "element card"),
            ([".subckt dut a", "V0 a b 1"], 2, "element card"),
            ([".subckt dut a", "r0 a b 1"], 2, "element card"),
            ([".subckt dut a", "## alter @m.x0[w] = 1"], 2, "element card"),
            ([".subckt dut a", "  * c"], 2, "blank"),
            ([".subckt dut a", ".include 'a.spice'"], 2, "element card"),
            ([".subckt dut a", ".param x=1"], 2, "element card"),
            ([".subckt dut a", ".option scale=2"], 2, "element card"),
            ([".subckt dut a", ".title *ng_script"], 2, "element card"),
            ([".subckt dut a", ".control"], 2, "element card"),
            ([".title t", ".subckt dut a"], 1, ".subckt card"),
            ([".subckt dut a", card, "+ w=1u"], 3, "continues no .subckt"),
            ([".subckt dut a", "* c", "+ b"], 3, "continues no .subckt"),
            ([".subckt dut a", card + " $ c"], 2, "positional word after"),
            ([".subckt dut a", card + " // c"], 2, "positional word after"),
            ([".subckt dut a", card + ";c"], 2, "doesn't begin an end comment"),
            ([".subckt dut a", card + " b"], 2, "positional word after"),
            # X cards: the PDK's cells, each with its own parameters, and
            # no parameter of the netlister's own.
            ([".subckt dut a", "X0 y a vss vss nfet w=1u"], 2, "one of the PDK's"),
            ([".subckt dut a", "X0 y a nfet.3 w=1u"], 2, "one of the PDK's"),
            ([".subckt dut a", "X0 y a nfet_03v3 params: w=1u"], 2, "one of the PDK's"),
            (
                [".subckt dut a", "X0 y a diode_nd2ps_03v3 area=1p"],
                2,
                "one of the PDK's",
            ),
            ([".subckt dut a", "X0 nfet_03v3"], 2, "without its nodes"),
            ([".subckt dut a", card + " nf=1"], 2, "gives nf, which isn't one"),
            ([".subckt dut a", card + " m=2"], 2, "gives m, which isn't one"),
            ([".subckt dut a", card + " W=2u"], 2, "gives W, which isn't one"),
            ([".subckt dut a", card + " w=2u"], 2, "gives w twice"),
            ([".subckt dut a", card + " par=2"], 2, "gives par, which isn't one"),
            ([".subckt dut a", card + " ledare_stress=1"], 2, "netlister's own"),
            ([".subckt dut a", card + " ledare_stress_on=0"], 2, "netlister's own"),
            ([".subckt dut a", card + " LEDARE_STRESS_DVTH0=0"], 2, "netlister's own"),
            (
                [".subckt dut a", "X0 a b cap_mim_2f0_m4m5_noshield w=5u"],
                2,
                "gives w, which isn't one",
            ),
            ([".subckt dut a", card.replace("w=1u", "w='1u'")], 2, "isn't a number"),
            ([".subckt dut a", card.replace("w=1u", "w={1u}")], 2, "isn't a number"),
            ([".subckt dut a", card.replace("w=1u", "w=-1u")], 2, "isn't a number"),
            ([".subckt dut a", card.replace("w=1u", "w=1uF")], 2, "isn't a number"),
            ([".subckt dut a", card.replace("w=1u", "w=1k")], 2, "isn't a number"),
            ([".subckt dut a", card.replace("w=1u", "w=1meg")], 2, "isn't a number"),
            # R and C cards: two nodes and a value, with no parameter, of
            # its own value's forms.
            ([".subckt dut a", "R0 a b"], 2, "two nodes and a value"),
            ([".subckt dut a", "C0 a b c 1f"], 2, "two nodes and a value"),
            ([".subckt dut a", "R0 a b 1k5"], 2, "isn't a number"),
            ([".subckt dut a", "R0 a b 1k"], 2, "isn't a number"),
            ([".subckt dut a", "R0 a b 1f"], 2, "suffix"),
            ([".subckt dut a", "R0 a b 1u"], 2, "suffix"),
            ([".subckt dut a", "C0 a b 1k"], 2, "isn't a number"),
            ([".subckt dut a", "R0 a b 1m"], 2, "suffix"),
            ([".subckt dut a", "C0 a b 1e309"], 2, "isn't a number"),
            ([".subckt dut a", "C0 a b 1e-100f"], 2, "isn't a number"),
            ([".subckt dut a", "C0 a b " + "1" * 22 + "f"], 2, "isn't a number"),
            ([".subckt dut a", "R0 a b 1000 r=2000"], 2, "parameter"),
            ([".subckt dut a", "R0 a b 1000 m=2"], 2, "parameter"),
            ([".subckt dut a", "R0 a b 1000 scale=2"], 2, "parameter"),
            ([".subckt dut a", "C0 a b 1f m=1000"], 2, "parameter"),
            ([".subckt dut a", "R.0 a b 1"], 2, "element card"),
            # D cards: an anode, a cathode and a model of the PDK's diodes'.
            ([".subckt dut a", "D0 a b"], 2, "without its anode"),
            ([".subckt dut a", "D0 a b c diode_nd2ps_03v3"], 2, "without its anode"),
            ([".subckt dut a", "D0 a b diode area=1p"], 2, "diodes' models"),
            ([".subckt dut a", "D0 a b nfet_03v3 area=1p"], 2, "diodes' models"),
            ([".subckt dut a", "D0 a b diode_nd2ps_03v3 m=2"], 2, "gives m"),
            ([".subckt dut a", "D0 a b diode_nd2ps_03v3 area=1a"], 2, "isn't a number"),
            # Nodes: names joined by ".", not the ground, `temper` or an
            # instance's node.
            ([".subckt dut a", "R0 a b# 1"], 2, "node"),
            ([".subckt dut a", "R0 a a..b 1"], 2, "node"),
            ([".subckt dut a", "R0 a .b 1"], 2, "node"),
            ([".subckt dut a", "R0 a b. 1"], 2, "node"),
            ([".subckt dut a", "R0 a 1b 1"], 2, "node"),
            ([".subckt dut a", "R0 a 0 1"], 2, "node"),
            ([".subckt dut a", "R0 a GND 1"], 2, "global ground"),
            ([".subckt dut a", "R0 a temper 1"], 2, "temperature"),
            ([".subckt dut a", "R0 a TEMPER 1"], 2, "temperature"),
            ([".subckt dut a", "X0 temper a vss vss nfet_03v3"], 2, "temperature"),
            ([".subckt dut temper"], 1, "temperature"),
            ([".subckt temper a"], 1, "names the subcircuit temper, on which"),
            ([".subckt TEMPER a"], 1, "names the subcircuit TEMPER, on which"),
            ([".subckt gnd a"], 1, "names the subcircuit gnd, which ngspice reads"),
            ([".subckt Gnd a"], 1, "names the subcircuit Gnd, which ngspice reads"),
            ([".subckt 0 a"], 1, "names a subcircuit outside"),
            ([".subckt dut a gnd"], 1, "global ground"),
            ([".subckt dut a", "R0 a b 1", ".ends other"], 3, "isn't the .ends"),
            ([".subckt dut a", ".ends", "R0 a b 1"], 3, "follows"),
            ([".subckt dut a", ".ends", ".subckt other a"], 3, "follows"),
        ):
            with self.subTest(lines=lines):
                text = (
                    "\n".join([*lines, ".ends", ""])
                    if ".ends" not in "".join(lines)
                    else "\n".join([*lines, ""])
                )
                with self.assertRaisesRegex(
                    SpiceError, rf"^dut: line {line} .*{message}"
                ):
                    parse("dut", text, _GF180)

    def test_what_it_refuses_of_the_whole(self) -> None:
        card = "X0 d g s b nfet_03v3 w=1u l=0.5u"
        for text, message in (
            ("* nothing\n", "no subcircuit"),
            (".subckt dut a\nR0 a b 1\n", "no subcircuit"),
            (".subckt dut a\nR0 a b 1\nR0 b a 1\n.ends\n", "two cards are named R0"),
            (
                ".subckt dut a\nR0a a b 1\nR0A b a 1\n.ends\n",
                "R0a and R0A differ in case",
            ),
            (".subckt dut a\nR0 a b 1\nR1 B a 1\n.ends\n", "b and B differ in case"),
            (".subckt dut a a\nR0 a b 1\n.ends\n", "pin a twice"),
            # A node named as one inside an instance, in any case, a pin
            # too, which ngspice would join.
            (f".subckt dut a\n{card}\nR0 x0.d a 1\n.ends\n", "node x0.d .* X0"),
            (f".subckt dut a\n{card}\nR0 X0.mid.t1 a 1\n.ends\n", "node X0.mid.t1"),
            (f".subckt dut a\n{card}\nR0 x0 a 1\n.ends\n", "node x0 "),
            (f".subckt dut x0.d\n{card}\nR0 x0.d a 1\n.ends\n", "node x0.d"),
        ):
            with self.subTest(text=text):
                with self.assertRaisesRegex(SpiceError, f"^dut: .*{message}"):
                    parse("dut", text, _GF180)
        # But not one whose first name is an R's, a C's or a D's, which
        # name no nodes, nor an X card's name's inside another name.
        parse(
            "dut",
            f".subckt dut a\n{card}\nR0 r0.n1 xx0.d 1\nC0 x0_d c0.t1 1f\n.ends\n",
            _GF180,
        )


if __name__ == "__main__":
    unittest.main()
