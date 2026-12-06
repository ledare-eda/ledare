# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The wiring's coupling into a sensitive net (dut.py's `coupling`) selects
declared signals and preserves extracted net identity; and what the block
under test carries of it for a spec, `layout().coupling`, is `coupling`'s of
each sensitive net (`wiring_coupling`)."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2, extraction_testing
from ledare.layout import extracted
from ledare.pdk import testing as pdk_testing
from ledare.schematic.intents import Aggressor, Sensitive, Symmetric
from ledare.schematic.schematic import Block, Netlist, bias, clock, ground, inp, out
from ledare.signoff import reports_pb2
from ledare.spec.dut import dut as dut_lib


def _extracted(source: Block, capacitors: str) -> Block:
    """The block of the extraction's typed result of `source`'s layout whose
    cards are `capacitors`' lines, and which passes LVS."""
    spice = (
        "* ledare: extracted from the GDS with sha256 test\n"
        f".subckt {source.name} {' '.join(source.pins)}\n{capacitors}\n.ends\n"
    )
    return extracted.of_extraction(
        source,
        extraction_testing.extraction(
            spice, pdk_testing.load("gf180mcuD"), list(source.pins)
        ),
        reports_pb2.LvsReport(
            cell=source.name,
            gds_sha256="test",
            netlists_match=True,
            properties_match=True,
        ),
    ).block


class CouplingTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def single(self) -> Block:
        """Ports and no devices, which the extractions stand in for:
        nothing in the extraction is on missing."""
        netlist = Netlist()
        netlist.add_intents(
            Aggressor("outd.n1"), Aggressor("missing"), Aggressor("ibias")
        )
        ports = [
            bias("ibias", no_connect=True),
            clock("clk", no_connect=True),
            out("outd.n1", no_connect=True),
            out("missing", no_connect=True),
            ground("vss", no_connect=True),
        ]
        return netlist.build("single", ports)

    def pair(self) -> Block:
        netlist = Netlist()
        unit = self.pdk.device_class("core").nmos(w=1000, l=500)
        netlist.add("M1", unit, d="outp", g="inp", s="vss", b="vss")
        netlist.add("M2", unit, d="outn", g="inn", s="vss", b="vss")
        netlist.add_intents(
            Symmetric(("M1", "M2")),
            Sensitive("inp"),
            Sensitive("inn"),
            Aggressor("inp"),
            Aggressor("inn"),
            Aggressor("outp"),
        )
        return netlist.build(
            "pair",
            [
                inp("inp"),
                inp("inn"),
                clock("clk", no_connect=True),
                out("outp"),
                out("outn"),
                ground("vss"),
            ],
        )

    def coupling(
        self, dut: Block, net: str, *, difference: bool = True
    ) -> dict[str, float]:
        return dut_lib.coupling(dut, self.pdk, net, difference=difference)

    def test_absolute_coupling_and_rc_nodes_in_farads(self) -> None:
        source = self.single()
        dut = _extracted(
            source,
            """
C1 outd.n1 ibias.t0 2f
C2 outd.n1.t2 ibias.n1 0.5f
C3 clk.n0 ibias 3f
C4 ibias.n1 ibias.t0 100f
C5 vss ibias 10p
Xmos outd.n1 ibias vss vss nfet_03v3 w=1u l=1u
""",
        )
        values = self.coupling(dut, "ibias")
        self.assertEqual(set(values), {"outd.n1", "missing", "clk"})
        self.assertAlmostEqual(values["outd.n1"] / 1e-15, 2.5)
        self.assertAlmostEqual(values["clk"] / 1e-15, 3)
        self.assertEqual(values["missing"], 0)
        self.assertEqual(dut.sensitive, source.sensitive)
        self.assertEqual(dut.aggressors, source.aggressors)
        self.assertEqual(dut.intents, source.intents)
        diagnostic = extracted.diagnostic(
            dut,
            "without_clock",
            lambda cards: circuit_pb2.Cards(
                cards=[card for card in cards.cards if card.name != "C3"]
            ),
        )
        self.assertEqual(self.coupling(diagnostic, "ibias")["clk"], 0)

    def test_signed_differential_coupling_and_asymmetric_aggressors(self) -> None:
        source = self.pair()
        dut = _extracted(
            source,
            """
C1 clk inp.n0 2f
C2 clk inn.n1 5f
C3 outp.t0 inp 4f
C4 outp.n1 inn 1f
C5 inp inn 99p
""",
        )
        positive = self.coupling(dut, "inp")
        negative = self.coupling(dut, "inn")
        self.assertEqual(set(positive), {"clk", "outp"})
        self.assertAlmostEqual(positive["clk"] / 1e-15, -3)
        self.assertAlmostEqual(positive["outp"] / 1e-15, 3)
        for net in positive:
            self.assertAlmostEqual(negative[net] / 1e-15, -positive[net] / 1e-15)
        # Each alone, not the difference: what moves each, alike or not.
        each = self.coupling(dut, "inp", difference=False)
        self.assertEqual(set(each), {"clk", "outp"})
        self.assertAlmostEqual(each["clk"] / 1e-15, 2)
        self.assertAlmostEqual(each["outp"] / 1e-15, 4)
        other = self.coupling(dut, "inn", difference=False)
        self.assertAlmostEqual(other["clk"] / 1e-15, 5)
        self.assertAlmostEqual(other["outp"] / 1e-15, 1)

    def test_schematic_is_zero_but_bad_queries_still_fail(self) -> None:
        for source, net in ((self.single(), "ibias"), (self.pair(), "inp")):
            with self.subTest(source=source.name):
                values = self.coupling(source, net)
                self.assertTrue(values)
                self.assertTrue(all(value == 0 for value in values.values()))
                for bad in ("typo", "vss", "clk"):
                    with self.assertRaisesRegex(ValueError, "not a sensitive net"):
                        self.coupling(source, bad)
        bare = Block(_extracted(self.single(), "").package)
        with self.assertRaisesRegex(ValueError, "source schematic"):
            self.coupling(bare, "ibias")

    def test_the_block_under_test_carries_each_sensitive_net_s_coupling(self) -> None:
        # Of every sensitive net, by its name, each aggressor's figure
        # `coupling`'s, a mirrored net's less its image's; before layout 0
        # of each.
        source = self.pair()
        dut = _extracted(
            source, "C1 clk inp.n0 2f\nC2 clk inn.n1 5f\nC3 outp.t0 inp 4f"
        )
        for block in (dut, source):
            with self.subTest(extracted=block is dut):
                found = dut_lib.wiring_coupling(block, self.pdk)
                self.assertEqual(sorted(found), ["inn", "inp"])
                for net, into in found.items():
                    expected = self.coupling(block, net)
                    self.assertEqual(
                        {a: (q.value, q.unit) for a, q in into.aggressors.items()},
                        {a: (value, "F") for a, value in expected.items()},
                    )
        self.assertAlmostEqual(
            dut_lib.wiring_coupling(dut, self.pdk)["inp"].aggressors["clk"].value
            / 1e-15,
            -3,
        )
        # A block of no sensitive net carries none.
        netlist = Netlist()
        plain = netlist.build("plain", [out("out", no_connect=True)])
        self.assertEqual(dut_lib.wiring_coupling(plain, self.pdk), {})


if __name__ == "__main__":
    unittest.main()
