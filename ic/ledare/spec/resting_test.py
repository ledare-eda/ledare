"""Tests of what a spec check's report says that its netlist rests on
(`runner.record_resting`): the extraction's estimate of its transistors'
nrs and nrd, and before layout, on a PDK whose models have the stress of
the diffusion's length, a schematic's transistors' want of it."""

from __future__ import annotations

import unittest
from types import SimpleNamespace
from typing import cast

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import extracted_marks as marks
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout
from ic.ledare.spec import runner, spec_report_pb2
from ic.ledare.spec import spec as spec_lib


def _schematic(pdk: pdk_lib.Pdk, mosfet: bool) -> Block:
    """A block of one core NMOS, or of one resistor of the PDK's first
    resistor class."""
    netlist = Netlist()
    if mosfet:
        core = pdk.device_class("core")
        nmos = core.nmos(w=core.min_width_nm, l=core.min_length_nm)
        netlist.add("M1", nmos, d="a", g="a", s="b", b="b")
    else:
        name = pdk.descriptor.resistor_classes[0].name
        resistor = pdk.resistor_class(name).resistor(l=10_000)
        netlist.add("R1", resistor, a="a", b="b", body="b")
    return netlist.build("dut", [inout("a"), ground("b")])


def _extracted(schematic: Block, marks: str = "") -> Block:
    """`schematic` as an extracted netlist would be, a module of SPICE text
    whose schematic it is, after `marks` (extracted_marks.py)."""
    module = circuit_pb2.Module(
        name="dut_extracted",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=schematic.module.ports,
        external_spice=circuit_pb2.ExternalSpice(
            subckt="dut_extracted",
            spice=marks + ".subckt dut_extracted a b\n.ends\n",
        ),
    )
    package = circuit_pb2.Package(top="dut_extracted", modules=[module])
    return Block(package, schematic=schematic)


def _recorded(pdk: pdk_lib.Pdk, dut: Block, extracted: bool) -> list[str]:
    report = spec_report_pb2.SpecReport(
        pdk=pdk.name,
        netlist=(
            spec_report_pb2.SpecReport.EXTRACTED
            if extracted
            else spec_report_pb2.SpecReport.SCHEMATIC
        ),
    )
    spec = cast(spec_lib.Spec, SimpleNamespace(pdk=pdk, dut=dut))
    runner.record_resting(spec, report)
    return list(report.resting)


class RestingTest(unittest.TestCase):
    def test_an_extraction_rests_on_ledares_estimate_where_it_gives_others(
        self,
    ) -> None:
        """On both PDKs an extracted netlist rests on Ledare's estimate of
        its transistors' nrs and nrd where the extraction counts some whose
        squares differ from the wide-contact reading alone, with how many
        and the most that it adds to a terminal; where it counts none, or
        has no transistors, it rests on none."""
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_lib.load(name)
            with self.subTest(pdk=name):
                schematic = _schematic(pdk, True)
                counted = marks.EstimatedSquares(2, 6, 0.0523416)
                marked = _extracted(
                    schematic, marks.estimated_squares_line(2, 6, 0.0523416)
                )
                self.assertEqual(
                    _recorded(pdk, marked, True), [runner.estimated_squares(counted)]
                )
                none = _extracted(schematic, marks.estimated_squares_line(0, 6, 0))
                self.assertEqual(_recorded(pdk, none, True), [])
                self.assertEqual(
                    _recorded(pdk, _extracted(_schematic(pdk, False)), True), []
                )

    def test_the_estimates_words_name_its_count_and_its_size(self) -> None:
        """The words name how many transistors rest on the estimate, of how
        many, and the most that it adds to a terminal, to two significant
        figures in the unit that keeps one to three digits before the
        point."""
        self.assertEqual(
            runner.estimated_squares(marks.EstimatedSquares(2, 6, 0.0523416)),
            "with Ledare's rough estimate of the diffusion's resistance where a "
            "source's or a drain's contacts don't span its width, in 2 of its 6 "
            "transistors, adding at most 52 mΩ a terminal",
        )
        self.assertIn(
            ", in its transistor, adding",
            runner.estimated_squares(marks.EstimatedSquares(1, 1, 0.004)),
        )
        for ohms, words in (
            (0.0041234, "4.1 mΩ"),
            (0.0523416, "52 mΩ"),
            (0.58, "580 mΩ"),
            (0.9996, "1.0 Ω"),
            (7.24, "7.2 Ω"),
            (1234, "1.2 kΩ"),
            (0.00004, "40 µΩ"),
        ):
            with self.subTest(ohms=ohms):
                self.assertTrue(
                    runner.estimated_squares(
                        marks.EstimatedSquares(1, 2, ohms)
                    ).endswith(f"adding at most {words} a terminal")
                )

    def test_a_schematic_leaves_out_the_stress_where_the_models_have_it(
        self,
    ) -> None:
        """Before layout, a schematic's transistors leave the stress of the
        diffusion's length out on sky130A, whose models have it, and on
        gf180mcuD, whose models have it at 0, leave nothing out."""
        expected = {"gf180mcuD": [], "sky130A": [runner.WITHOUT_STRESS]}
        for name, words in expected.items():
            pdk = pdk_lib.load(name)
            with self.subTest(pdk=name):
                self.assertEqual(
                    pdk.descriptor.simulation.diffusion_stress, bool(words)
                )
                self.assertEqual(_recorded(pdk, _schematic(pdk, True), False), words)
                self.assertEqual(_recorded(pdk, _schematic(pdk, False), False), [])


if __name__ == "__main__":
    unittest.main()
