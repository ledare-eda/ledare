"""Coupling measurements select declared signals and preserve extracted net
identity; and what the block under test carries of them for a spec of data,
`layout().coupling`, is what a Python spec's `coupling` gives."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ledare.layout import extracted
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic.intents import Aggressor, Sensitive, Symmetric
from ledare.schematic.schematic import Block, Netlist, bias, clock, ground, inp, out
from ledare.signoff import verification_pb2
from ledare.spec.conditions import Condition, nominal
from ledare.spec.dut import dut as dut_lib
from ledare.spec.spec import Spec, expect, record, spec


def _extracted(source: Block, capacitors: str) -> Block:
    spice = (
        "* ledare: extracted from the GDS with sha256 test\n"
        f".subckt {source.name} {' '.join(source.pins)}\n{capacitors}\n.ends\n"
    )
    return extracted.block(
        source,
        spice,
        verification_pb2.LvsReport(
            cell=source.name,
            gds_sha256="test",
            netlists_match=True,
            properties_match=True,
        ),
        pdk_lib.load("gf180mcuD"),
    )


class CouplingTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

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

    def check(self, dut: Block) -> Spec[NoParameters, NoRequirements]:
        return Spec(dut, self.pdk, NoParameters())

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
        values = self.check(dut).coupling("ibias")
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
            lambda s: replace(
                s,
                body=tuple(c for c in s.body if isinstance(c, str) or c.name != "C3"),
            ),
            self.pdk,
        )
        self.assertEqual(self.check(diagnostic).coupling("ibias")["clk"], 0)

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
        positive = self.check(dut).coupling("inp")
        negative = self.check(dut).coupling("inn")
        self.assertEqual(set(positive), {"clk", "outp"})
        self.assertAlmostEqual(positive["clk"] / 1e-15, -3)
        self.assertAlmostEqual(positive["outp"] / 1e-15, 3)
        for net in positive:
            self.assertAlmostEqual(negative[net] / 1e-15, -positive[net] / 1e-15)
        # Each alone, not the difference: what moves each, alike or not.
        each = self.check(dut).coupling("inp", difference=False)
        self.assertEqual(set(each), {"clk", "outp"})
        self.assertAlmostEqual(each["clk"] / 1e-15, 2)
        self.assertAlmostEqual(each["outp"] / 1e-15, 4)
        other = self.check(dut).coupling("inn", difference=False)
        self.assertAlmostEqual(other["clk"] / 1e-15, 5)
        self.assertAlmostEqual(other["outp"] / 1e-15, 1)

    def test_schematic_is_zero_but_bad_queries_still_fail(self) -> None:
        for source, net in ((self.single(), "ibias"), (self.pair(), "inp")):
            with self.subTest(source=source.name):
                values = self.check(source).coupling(net)
                self.assertTrue(values)
                self.assertTrue(all(value == 0 for value in values.values()))
                for bad in ("typo", "vss", "clk"):
                    with self.assertRaisesRegex(ValueError, "not a sensitive net"):
                        self.check(source).coupling(bad)
        bare = Block(_extracted(self.single(), "").package)
        with self.assertRaisesRegex(ValueError, "source schematic"):
            self.check(bare).coupling("ibias")

    def test_the_block_under_test_carries_each_sensitive_net_s_coupling(self) -> None:
        # Of every sensitive net, by its name, each aggressor's figure the
        # Python spec's, a mirrored net's less its image's; before layout
        # 0 of each.
        source = self.pair()
        dut = _extracted(
            source, "C1 clk inp.n0 2f\nC2 clk inn.n1 5f\nC3 outp.t0 inp 4f"
        )
        for block in (dut, source):
            with self.subTest(extracted=block is dut):
                found = dut_lib.wiring_coupling(block, self.pdk)
                self.assertEqual(sorted(found), ["inn", "inp"])
                for net, into in found.items():
                    expected = self.check(block).coupling(net)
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

    def test_spec_expectation_checks_and_records_the_measured_coupling(self) -> None:
        class CouplingSpec(
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture of coupling, which simulates nothing",
            no_activity="a fixture of coupling, which simulates nothing",
        ):
            @spec()
            def test_coupling(self, condition: Condition) -> None:
                total = sum(abs(c) for c in self.coupling("ibias").values())
                expect(Quantity(value=total, unit="F"), "coupling").at_most(
                    Quantity(value=1e-15, unit="F")
                )

        dut = _extracted(self.single(), "C1 clk ibias 2f")
        (condition,) = nominal.resolve(self.pdk)
        report = record("test_coupling", condition)
        CouplingSpec(dut, self.pdk, NoParameters()).test_coupling(condition)
        (measurement,) = report.measurements
        self.assertFalse(measurement.passed)
        self.assertAlmostEqual(measurement.value / 1e-15, 2)


if __name__ == "__main__":
    unittest.main()
